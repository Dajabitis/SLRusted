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

## Oracle comparisons

The existing `oracle-plugin` can capture Facility seed, rooms, doors, network identities,
pickups and initial component serialization. `SLORACLE_EXTENDED=1` additionally captures
spawnpoints, role stats and raycasts. Existing data-dependent Rust tests compare generated
maps, network-object spawns and selected extended data; their own matching and tolerance
rules apply. Missing captures are skipped. Runtime door/lift behavior, inventory, health,
respawn and event sequences do not yet have a complete reference suite; do not infer them
from a generic JSON comparison.

Run the plugin only on an isolated official dedicated server installed by the owner, with
`SLORACLE_OUT` set to a private local directory. Keep its dumps and any Rust snapshots under
`data/` or `target/`, never in Git. For already available, semantically comparable captures:

```powershell
cargo run -p oracle-normalize -- diff target/private/oracle.json target/private/rust.json --json target/private/diff.json
# If the capture contract justifies these exclusions, opt in explicitly:
cargo run -p oracle-normalize -- diff target/private/oracle.json target/private/rust.json --ignore-path /metadata/timestamp --float-tolerance 0.001 --json target/private/diff.json
cargo test -p oracle-normalize
```

The comparator checks every field, integer and array position by default. Only explicitly
named JSON Pointer paths are ignored; an unknown path is rejected. An optional absolute
tolerance applies only when both numbers are floats. It does not automatically remap runtime
IDs, match reordered objects, export SLRusted state, verify game version/seed compatibility,
or prove that two dumps describe the same test conditions. A diff is evidence to investigate,
not by itself proof of a game bug. The JSON report records comparison options and paths, not
values; paths can themselves contain sensitive dictionary keys, so reports remain private.
The `normalize` command prints its input to stdout and must also be treated as sensitive.
The local Facility oracle paths were unavailable in this worktree during this verification;
no new official-server differential result is claimed.

## Existing tools and open work

- `sl-bot`: offline protocol client, scenario runner and bounded load driver. See
  [sl-bot-scenarios.md](sl-bot-scenarios.md); a protocol bot does not model Unity rendering,
  client physics, animations or production authentication. It accepts loopback addresses only,
  requests graceful server shutdown, and records duplicate active-id spawns. The
  `multi-client-join.toml` scenario checks 1, 2, 5 and 10 connected clients and unique player
  identifiers. Scenario waits continue polling all clients, and a null plaintext response
  fails its check if the target disconnects. Scenario reports omit parameters, event contents and server logs.
  On 2026-11-27 the local offline run passed the join, 10-client, late-join/reconnect,
  three-restart, door/damage/death, pickup/drop and one inventory TargetRPC recipient
  scenario. The RPC check covers a bounded observation window, not every RPC. Reports are local under
  `target/verification/bot/`; these runs do not validate the official client.
- `oracle-plugin` and `oracle-normalize`: locally generated references and strict structural
  comparisons; coverage depends on which reference captures are actually available.
- `fuzz`: reproducible stable-Rust property tests; decoder, rejection and local schema-aware
  runs and their limits are recorded in [fuzz-results.md](fuzz-results.md). The tests do not
  yet cover every Command handler or prove bounded memory and execution time. A separate
  property runs fragmented reliable messages between connected synthetic LiteNetLib peers
  under seeded loss/reordering/duplication; 512 local cases passed.
- `protocol-replay`: offline decoder/server replay with explicit framing and seeded
  application-level delay/loss/jitter. Recording keeps only sanitized control messages; it is
  not a full session capture or transport simulation. On 2026-11-27 a private offline run
  recorded and replayed 126 allowlisted control messages without violations; repeated
  synthetic runs with the same seed produced identical reports. See [protocol-replay.md](protocol-replay.md).
- `sl-bot load --profile smoke|stress` runs an explicit bounded local workload and samples
  opt-in server metrics. On 2026-11-27, the stress profile completed with 10/10 clients,
  five reconnects and three restarts, with no bot decode or poll errors. For 1,959 game-tick
  samples the p50/p95/p99 bucket upper bounds were 2.048/4.096/8.192 ms. Resident memory
  rose from about 171 to 185 MiB during the short window; the player gauge returned to its
  pre-join level after about 0.2 s. This single run is not a leak test or a Unity-client
  performance claim. See [sl-bot-scenarios.md](sl-bot-scenarios.md) for the methodology.
  A separate five-minute run with five bots completed 35 reconnects and 20 restarts; its
  tick p50/p95/p99 upper bounds were 2.048/8.192/46.336 ms over 11,756 samples. Resident
  memory rose from about 171 to 210 MiB during that window. Longer measurement is needed to
  distinguish retained allocation from a leak.
- Network resource guards and their unproven compatibility boundaries are described in
  [resource-limits.md](resource-limits.md). Receive-generated transport replies now use the
  same transmit queue cap and byte accounting as other datagrams. Fragment reassembly stores
  received parts sparsely instead of allocating all declared slots on the first packet; its
  finite per-peer limits do not establish a global memory bound.
- `version-diff`: comparisons of messages, serialization, prefabs, available animation data,
  maps and colliders. Missing sections are reported, and `--require-complete` rejects missing
  supported inputs. A local export compared with itself had no differences; no new cross-version
  game comparison was run. See [version-upgrade-workflow.md](version-upgrade-workflow.md).
- Release packaging normalizes ZIP timestamps, order and permissions, rejects dirty source and
  existing output, and marks a reused binary as unverified. Reproducible ZIP bytes do not prove
  that separate Rust builds are reproducible; see [release-process.md](release-process.md).
- The existing opt-in metrics expose tick and send-phase histograms, transport queue sizes,
  message/error/auth counters, objects and resident memory when available. An active Mirror
  connection gauge excludes the host, and a separate counter records message events delivered
  to the consumer. The fragment-assembly gauge is sampled after transport updates; queue-wait
  latency and gameplay handler completion are not measured; see
  [observability.md](observability.md). A two-bot local smoke run on 2026-11-27 observed
  active connections go 0 → 2 → 0 and successfully scraped the delivery counter.
- CI configures Windows and Linux release builds, formatting, strict Clippy, workspace tests,
  a bounded seeded fuzz smoke, data-free bot unit tests, synthetic Python suites and a
  synthetic coverage scan/report/gate. It uploads the synthetic report, check outcomes and
  toolchain version; detailed test output is in the job log. The coverage gate checks invented
  fixtures, not game-protocol coverage. A full bot join and asset-dependent oracle tests need
  private local assets and skip in CI. The Windows commands were exercised locally; Linux and
  GitHub-hosted jobs have not been run in this worktree.

Complete client verification, exhaustive scenario coverage, oracle captures for all mechanics,
all-command fuzzing, production-like load measurements and long-duration soak remain open.
The [Rust event API](plugin-api.md) currently covers only Mirror connection events and has no
runtime plugin loader or full LabAPI compatibility.
The checked-in historical protocol report predates the corrected scanner and is not a current
coverage measurement. No full-coverage or performance claim follows from these tools alone.
