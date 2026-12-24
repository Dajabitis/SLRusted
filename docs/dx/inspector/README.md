# SLForge Inspector (DX-04)

Offline developer tool. It reads NDJSON event records from supplied files and
writes a deterministic JSON report and/or a Markdown report that summarises
plugin/generation lifecycle, event subscriptions, call counts, callback
duration percentiles, exceptions, command queues, active timers, unload/reload
state, stale handles and operation failure reasons.

Status: **IMPLEMENTED · STATIC VERIFIED** (offline fixtures and stdlib tests).
Not RUNTIME VERIFIED: the production runtime does not emit this stream yet and
the inspector has no runtime integration. Not ACCEPTED: awaiting review.

Normative input and report definitions are in [SCHEMA.md](SCHEMA.md).

## Boundary

The inspector exists to make developer-experience data reviewable **before**
any runtime telemetry integration is approved:

* reads only the files/directories given on the command line; never connects
  to the SLForge runtime, a game client, a server or the network;
* Python 3 standard library only; no third-party packages, no .NET assemblies,
  no Rust crates, no plugin loading;
* no runtime assembly imports, no analyzer code in production paths and no
  live game data — all shipped fixtures are synthetic;
* output is deterministic: no wall clock, random value, absolute path, locale
  formatting or environment-dependent ordering;
* no writes outside the requested output files.

## Quick start

Run from the repository root with an isolated Python interpreter:

```powershell
# All shipped fixtures -> files
python -I tools/slforge-inspector/inspector.py `
  --fixture-dir tools/slforge-inspector/fixtures `
  --json inspector-report.json `
  --markdown inspector-report.md

# One exported stream -> JSON on stdout
python -I tools/slforge-inspector/inspector.py `
  --input path/to/events.ndjson
```

`--input FILE` is repeatable. `--fixture-dir DIR` loads every `*.ndjson`
directly inside `DIR` in sorted file-name order and is repeatable. Files are
processed in command-line order, then in line order. The launcher adds the
tool directory to `sys.path` itself, so `python -I` works.

## CLI

| Option | Meaning |
|---|---|
| `--input FILE` | NDJSON input file; repeatable. |
| `--fixture-dir DIR` | All `*.ndjson` directly in `DIR`, sorted; repeatable. |
| `--json FILE` | Write the JSON report; `-` writes it to stdout. |
| `--markdown FILE` | Write the Markdown report; `-` writes it to stdout. |
| `--title TEXT` | Report title (default `SLForge Inspector Report`). |
| `--strict` | Return exit code 3 if any input problem exists. |
| `--version` | Print the tool version and exit. |

With no `--json`/`--markdown` flag, the JSON report goes to stdout. At least
one `--input` or `--fixture-dir` is required.

Exit codes: `0` success (in tolerant mode problems are listed in the report but
do not fail the run), `2` usage error / unreadable input / unwritable output,
`3` input problems under `--strict`. In tolerant mode the JSON report and the
problem list are still produced, and a problem count is printed to stderr.

## What is reported

| View | Question answered |
|---|---|
| `plugins` | Current state, last state tick, current generation and active subscription count per plugin. |
| `generations` | Per-generation state, load/unload ticks, reload count and event count. |
| `unloadReload` | Unload and reload event counts, per-plugin, and generations left unloaded. |
| `subscriptions` | Active/inactive subscriptions with event type, registration ticks and unregister reason. |
| `calls` | Scheduled/executed/succeeded/failed/completed/exception counts by callback and plugin, plus duration percentiles. |
| `exceptions` | Grouped callback exceptions with counts and first/last `seq`. |
| `commandQueues` | Per-plugin queue action counts, queue depth, per-command breakdown and failure reasons. |
| `timers` | Registered vs cancelled timers, active timers sorted by due tick, and registration details. |
| `staleHandles` | Stale handle records plus skipped-stale call and skipped-queue reference counts. |
| `failures` | Grouped operation failure reasons from callback failures, failed commands and plugin operation failures. |
| `problems` | Every input/validation problem: line, code and message. |

Every view carries `available` and `records`. An unavailable view (no
supporting records in the input) reports `null` for numeric summaries and
`unavailable` in Markdown — never a fabricated zero. State is derived from the
records in input order; `seq` is only a per-file declaration and is not used to
reorder records.

### Callback duration percentiles

Percentiles are computed only over `callback.completed.durationMs` and use the
**nearest-rank** method: sort the `N` samples ascending, take
`k = ceil(p / 100 * N)` (clamped to `1..N`), and return the k-th sample. No
interpolation is performed. The report includes `method`, `count`, `p50`,
`p95`, `p99` and `missing` (completed records without `durationMs`), both
overall and per callback. With no samples the percentiles are `null` /
`unavailable`, never `0`. Exact formula and examples: [SCHEMA.md §3](SCHEMA.md#3-percentile-method-nearest-rank).

## Input

NDJSON: one JSON object per line, UTF-8 (a leading byte-order mark is
tolerated); blank and `#`-comment lines are skipped. Each object needs `schemaVersion: 1` and a known `record`; `seq` and
`tsMicros` are optional, `tick` and other fields are record-specific. `seq` is
unique per input file. Unknown extra fields are ignored. The full envelope,
record catalogue, validation rules and problem codes are in
[SCHEMA.md §1](SCHEMA.md#1-input-ndjson-event-records).

Validation is tolerant by default: a malformed line does not hide later valid
records. Some envelope problems (`missing-schema-version`, bad `seq` or
`tsMicros`, duplicate `seq`) are reported while the record is still used;
unknown record types and records with invalid required/enum/numeric fields are
reported and excluded from views. `--strict` makes any problem fatal. Details
are in the table in SCHEMA.md §1.

## Fixtures

All fixtures are synthetic and use only example plugin, callback and timer
names. They intentionally cover dense and sparse input.

| File | Records | Purpose |
|---|---|---|
| `fixtures/synthetic-session.ndjson` | 52 | One session with two plugins: reload (new generation), unload, subscriptions, calls with durations and a missing duration, two exceptions, a command queue with a failure and a skip, three timers, two stale handles, three failure reasons. |
| `fixtures/synthetic-reload.ndjson` | 11 | Reload-specific transition: generation reloaded then a new generation loaded and unloaded, subscriptions unregistered with reasons. |
| `fixtures/synthetic-sparse.ndjson` | 1 | Single plugin record: `plugins` is available, every other view is unavailable and reports `null`. |

`--fixture-dir` on the shipped directory loads all three (64 records, 0
problems).

## Tests

Standard library `unittest`; no installation step, no network, no .NET, no
Cargo, no game or server launch:

```powershell
python -I -m unittest discover -s tools/slforge-inspector/tests -t tools/slforge-inspector -v
```

Coverage (64 tests, all passing on Python 3.13.13):

* `test_percentiles.py` — nearest-rank definition, empty input, rounding,
  unsorted input, 100-sample reference, helper guards.
* `test_loader_validate.py` — NDJSON comments/blanks, invalid JSON, leading
  BOM, non-finite numbers, sorting and order, duplicate `seq` scoping,
  envelope, required fields, enums, numeric bounds, unknown record types,
  strict mode.
* `test_report.py` — every view against the session/reload/sparse fixtures,
  combined inputs, `null`-not-zero for unavailable views, tolerant handling of
  bad lines, failure/percentile/queue/stale-handle semantics.
* `test_cli.py` — stdout default, file outputs, `-`, exit codes 0/2/3, strict
  versus tolerant mode, missing paths, version flag, title.
* `test_determinism.py` — two builds and two separate launcher processes
  produce byte-identical JSON and Markdown; no wall clock or absolute paths.

Command-line smoke check:

```powershell
python -I tools/slforge-inspector/inspector.py `
  --fixture-dir tools/slforge-inspector/fixtures --json out.json --markdown out.md
```

## Layout

```
tools/slforge-inspector/
  inspector.py                 authoritative launcher (sys.path bootstrap)
  slforge_inspector/
    cli.py                     argument parsing, exit codes, file output
    loader.py                  NDJSON parsing and input collection
    validate.py                envelope, record, enum and numeric validation
    model.py                   record/problem models
    aggregate.py               report views
    percentiles.py             nearest-rank duration summary
    json_report.py             deterministic JSON renderer
    markdown.py                Markdown renderer
    errors.py                  error types
    __init__.py, __main__.py   version and `python -m` entry
  fixtures/                    synthetic NDJSON examples
  tests/                       stdlib unittest suite
docs/dx/inspector/
  README.md                    this file
  SCHEMA.md                    input and report formats
```

## Limitations and open issues

* No runtime telemetry integration by design. The runtime does not yet emit
  these records; the vocabulary and report shape may change while the DX
  direction is under review (hence `schemaVersion: 1` / `reportVersion: 1`).
* Inputs are read fully into memory and reports are built in memory; this is
  intended for development-sized streams, not production volumes. Streaming
  and incremental reports are not implemented.
* State is derived only from the supplied records. "Active" timers and
  subscriptions mean registered and not cancelled/unregistered in the stream;
  no tick clock or real-time scheduler state is consulted. Stale handles are
  only reported if a producer emits `staleHandle` records or skip outcomes.
* Only `callback.completed.durationMs` feeds latency statistics. No tick-level
  durations, histograms, other percentile methods or interpolation are
  provided.
* `seq` is a per-file declaration; unique `seq` across a whole invocation is
  not required or checked. The report ordering is input order.
* Failure reasons and stale-handle reasons are free-form strings owned by the
  producer and are not normalised; grouping is by exact text.
* The inspector is a DX-only offline tool. It is not wired into `slforge-cli`,
  release gates or production builds, and it does not modify runtime code.

## Ownership

Agent 4 (DX-04 Inspector) owns `tools/slforge-inspector/**` and
`docs/dx/inspector/**`. The DX boundary and direction are described in
[`docs/dx/status/ARCHITECTURE.md`](../status/ARCHITECTURE.md).
