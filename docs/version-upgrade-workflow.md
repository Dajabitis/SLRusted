# Version upgrade workflow

Compare private exports from two local installations before updating gameplay code. Extracted
schemas, assets, manifests and reports may contain game-derived information; keep them local
and never commit them. Do not overwrite the shared `data/world` directory.

## Isolated export and comparison

Create the asset-extractor virtual environment as described in the README. Then, from a
workspace with access to both installations and an existing previous export:

```powershell
python -I tools/version-diff/update.py --game "C:/path/to/new/dedicated-server" --previous "C:/private/old-export" --exports target/private/exports --label new-build
```

`update.py` checks the installed files, extracts schema and world data into the named export,
records local hashes, compares it with the previous export and runs a coverage scan. It does
not replace the current schema or world. A label must name a single child of the exports root;
an existing export requires `--force`, which may overwrite files in that isolated export.
`--report-only PATH` skips extraction and writes the report and coverage inside PATH. These
outputs are private too. The command returns 0 for no breaking changes, 1 for breaking
changes or failed recommended tests, and 2 for invalid input or a failed scan.

To compare existing exports separately, with optional reports:

```powershell
python -I tools/version-diff/diff.py "C:/private/old-export" target/private/exports/new-build --json target/private/diff.json --markdown target/private/diff.md
```

Both inputs need a readable `schema/schema.json`. Missing or unreadable world files are
listed as warnings and in `missing_inputs`; their sections are not compared. Add
`--require-complete` to reject a comparison unless every input supported by this tool is
present and readable. This option checks the tool's inputs, not the completeness of the
game's extracted data. In particular, the current default asset extractor does not produce
`world/locker_anim.json`: compare this section only when compatible local captures are
available for both versions. A zero exit code without `--require-complete` therefore does
not imply that every section was compared.

The tool compares message fields and writers, RPCs, readers/writers, SyncVar layouts and
types, enum values and storage types, item and prefab data, available firearm/door/locker
animation data, maps and colliders. It cannot detect arbitrary changes in game code or
animation data the extractors do not provide. Read
[protocol-audit-limitations.md](protocol-audit-limitations.md) before interpreting a diff.
Severity and affected Rust modules are review hints, not proofs of client compatibility.

For a data-free demonstration, the following uses invented synthetic fixtures. Exit code 1 is
expected because the fixtures deliberately contain breaking changes:

```powershell
python -I tools/version-diff/update.py --self-test
```

## Coverage and tests after a port

Generate both sides with the same scanner version and keep the results private:

```powershell
python -I tools/protocol-audit/audit.py scan --data "C:/private/old-export" --workspace . --out target/private/coverage-old.json
python -I tools/protocol-audit/audit.py scan --data target/private/exports/new-build --workspace . --out target/private/coverage-new.json
python -I tools/protocol-audit/audit.py compare target/private/coverage-old.json target/private/coverage-new.json --out target/private/coverage-diff.json
python -I tools/protocol-audit/audit.py check --coverage target/private/coverage-new.json --baseline target/private/coverage-old.json
```

The historical committed 0.1.0 aggregate baseline cannot be used with scanner 0.2.0. The
coverage statuses are static evidence, not a measure of complete behaviour. Test suites may
read `data/` rather than the new export; run them in a separate workspace configured with
the intended private data. `update.py --run-tests` runs recommendations against the current
workspace data and does not change that configuration.

```powershell
python -I tools/protocol-audit/tests/test_audit.py
python -I tools/version-diff/tests/test_diff.py
python -I tools/version-diff/tests/test_cli.py
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --no-fail-fast
```

When references are available, also run the relevant local oracle comparisons and offline
bot scenarios. Only the owner records actual graphical-client verification. Older game
versions are useful for identifying changes; use the targeted version as the source of truth.
