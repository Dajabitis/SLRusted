# Verification infrastructure

This guide describes the test tools in the workspace and their limits. The game data, local
coverage reports, oracle captures and network recordings are private local artifacts; do not
commit or redistribute them. Tests must not connect to the Central Server or a public server.

## Protocol coverage

`tools/protocol-audit` reads a local extracted schema and world data without modifying them.
Its JSON contains rows for messages, Commands, RPCs, SyncVars, SyncObjects, serializers,
item and role enum values, effects, role subroutines and extracted world objects. The
`scp_ability` and `interactable_object` facets select subroutines and network behaviours in
the corresponding extracted namespaces; they do not enumerate classes missing from the
extractor. `original_class`, `id`, `schema_presence`, `evidence`, `tests`,
`implementation_completeness`, `implementation_absence` and
`client_verification_required` are recorded separately for each row.

The legacy `status` field is a textual matcher result, **not proof of a complete feature**.
Evidence and test matches can be false positives or miss indirect code. `not_detected` means
only that this matcher found no candidate. A real-client verification is recorded only from
the owner's explicit `client_verified.json` entry. The schema does not establish network
message direction. The schema does not enumerate every damage handler, ability or
interactable, and missing input files make corresponding categories incomplete. See
[protocol-audit-limitations.md](protocol-audit-limitations.md).

```powershell
# Run from the workspace; DATA is your private, locally extracted data directory.
python -I tools/protocol-audit/audit.py scan --data DATA --workspace . --out target/verification/coverage.json
python -I tools/protocol-audit/audit.py report --coverage target/verification/coverage.json --markdown target/verification/coverage.md --csv target/verification/coverage.csv
python -I tools/protocol-audit/audit.py check --coverage target/verification/coverage.json
python -I tools/protocol-audit/audit.py compare target/verification/before.json target/verification/coverage.json --out target/verification/diff.json
python -I tools/protocol-audit/tests/test_audit.py
```

`check` fails when the schema is missing or a baseline's inputs are missing. A baseline must
use the same scanner version: the historical committed 0.1.0 aggregate baseline predates the
corrected heuristics. Generate both baseline and current coverage locally with 0.2.0 before
using `check --baseline`; keep both files private. The diff includes changed evidence flags
and test references even when the legacy status is unchanged.

## Existing tools and open work

- `sl-bot`: offline protocol client, scenario runner and bounded load driver. See
  [sl-bot-scenarios.md](sl-bot-scenarios.md); a protocol bot does not model Unity rendering,
  client physics, animations or production authentication. It accepts loopback addresses only,
  requests graceful server shutdown, and records duplicate active-id spawns. The
  `multi-client-join.toml` scenario checks 1, 2, 5 and 10 connected clients and unique player
  identifiers. Scenario reports omit parameters, event contents and server logs.
  On 2026-11-27 the local offline run passed the join, 10-client, late-join/reconnect,
  three-restart, door/damage/death and pickup/drop scenarios. Reports are local under
  `target/verification/bot/`; these runs do not validate the official client.
- `oracle-plugin` and `oracle-normalize`: locally generated references and normalization;
  coverage depends on which reference captures are actually available.
- `fuzz`: reproducible stable-Rust property tests; see [fuzz-results.md](fuzz-results.md).
- `protocol-replay`: offline decoder/server replay; see [protocol-replay.md](protocol-replay.md).
- `version-diff`: comparisons of local extracted versions; see
  [version-upgrade-workflow.md](version-upgrade-workflow.md).
- CI has Windows/Linux builds, formatting, Clippy and workspace tests. Data-dependent
  checks cannot run without the private local assets.

Complete client verification, exhaustive scenario coverage, oracle captures for all mechanics,
all-command fuzzing, production-like load measurements and long-duration soak remain open.
The checked-in historical protocol report predates the corrected scanner and is not a current
coverage measurement. No full-coverage or performance claim follows from these tools alone.
