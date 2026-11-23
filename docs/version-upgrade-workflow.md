# Version upgrade workflow

How to move SLRusted to a new SCP:SL build without guessing what broke. Everything here is
local and reproducible; extracted data is never committed (see README.md "Legal").

## Tools

| Tool | Purpose |
|---|---|
| `tools/protocol-audit/audit.py` | coverage table of the current workspace vs. extracted data (`scan`, `report`, `compare`, `check`) |
| `tools/version-diff/diff.py` | structural diff of two extracted exports, with severity and impact hints |
| `tools/version-diff/update.py` | the whole update pipeline: extract → hash → diff → report → tests |

## One-command update

```sh
python -I tools/version-diff/update.py \
  --game "C:/Program Files (x86)/Steam/steamapps/common/SCP Secret Laboratory Dedicated Server"
```

What it does, in order:

1. **Checks the game files** (`Assembly-CSharp.dll`, `Mirror.dll`, `Mirror.Components.dll`,
   `globalgamemanagers`). A missing build produces a clear error and points at `--self-test`.
2. **Extracts the schema** with `tools/schema-extract` into an isolated directory
   `data/exports/<label>/schema/` and reads the game version from it.
3. **Extracts the assets** with `tools/asset-extract` into `data/exports/<label>/world/`.
4. **Writes `export_manifest.json`** with SHA-256 hashes of the input DLLs and every output
   JSON, so an export can be tied to an exact build later.
5. **Diffs against the previous export** (default `data/`, override with `--previous`).
6. **Writes `compatibility_report.json`** into the export directory and prints the breaking
   changes with the potentially affected Rust modules.
7. **Runs the coverage scan** against the new export (the workspace code is unchanged, so
   this shows which handlers no longer match the new protocol names).
8. With `--run-tests`, runs the test suites the diff recommends. Note the tests read `data/`,
   not the export: promote first if you want them on the new data.

Safety rules built into the script:

- an existing export directory is never overwritten without `--force`;
- `data/` itself is never written — promoting an export is a manual step:
  copy `data/exports/<label>/schema` and `world` over `data/schema` and `data/world`
  (keep a backup of the old ones if you want to diff again later);
- no gameplay code is modified, ever;
- exit codes: `0` no breaking changes, `1` breaking changes (or failed tests), `2` input error.

Without the game installed, exercise the whole report path on committed synthetic fixtures:

```sh
python -I tools/version-diff/update.py --self-test
```

## Manual steps (same pipeline, piece by piece)

```sh
# 1. extract into an isolated directory
dotnet run -c Release --project tools/schema-extract -- "$SL/SCPSL_Data/Managed" data/exports/new/schema/schema.json
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py "$SL/SCPSL_Data" data/exports/new/world

# 2. diff old vs new (exit 1 = breaking changes)
python -I tools/version-diff/diff.py data data/exports/new --json data/audit/diff.json --markdown data/audit/diff.md

# 3. coverage of the current code against the new data
python -I tools/protocol-audit/audit.py scan --data data/exports/new --out data/audit/coverage-new.json
python -I tools/protocol-audit/audit.py compare data/audit/coverage.json data/audit/coverage-new.json

# 4. after fixing the code and promoting the data: regenerate the report and gate
python -I tools/protocol-audit/audit.py scan --data data --out data/audit/coverage.json
python -I tools/protocol-audit/audit.py report --coverage data/audit/coverage.json --markdown docs/protocol-coverage.md
python -I tools/protocol-audit/audit.py check --coverage data/audit/coverage.json --baseline tools/protocol-audit/baseline.json
```

## Reading the diff

- **BREAKING** — the wire protocol or a data contract changed: message ids/payloads, RPC
  hashes/signatures/kinds, SyncVar order and dirty bits, SyncObject layout, custom writers,
  enum numeric values, asset/scene ids, component order, subroutine (SyncIndex) order,
  physics layers/matrix, shared mesh order. Fix the Rust side before connecting clients of
  the new version.
- **BEHAVIOR** — gameplay-visible data changed (balance fields, spawnpoints, room metadata,
  collider geometry). The protocol still works; the numbers need re-checking.
- **INFO** — additions and renames with stable ids.
- **NOISE** — unstable metadata (extraction-run path-id room keys, typetree failure counters).
  Excluded unless `--include-noise`.

Every change row lists potentially affected Rust modules and the test suites to rerun. These
are hints per area, not a call-graph analysis — see
[protocol-audit-limitations.md](protocol-audit-limitations.md).

## After the port

1. Regenerate `docs/protocol-coverage.md` from a fresh scan (it is committed; the underlying
   `coverage.json` stays local).
2. If the implemented counts legitimately changed, update `tools/protocol-audit/baseline.json`
   (aggregate counts only — no game-derived names) in the same commit.
3. Record anything you actually verified in the real client in
   `tools/protocol-audit/client_verified.json` (key, note, date). This is the only path to
   CLIENT_VERIFIED.
4. Run the full gate: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo test --workspace --no-fail-fast`, plus the Python suites:

```sh
python -I tools/protocol-audit/tests/test_audit.py
python -I tools/version-diff/tests/test_diff.py
python -I tools/version-diff/tests/test_cli.py
```

## Comparing against older game versions

Older builds (e.g. a 14.2.8 installation) can be extracted the same way into their own export
directory and diffed against the current one. Old versions are for finding *what changed* —
never for replacing current values: 14.2.9 (or whatever the server targets) stays the source
of truth for the running code.