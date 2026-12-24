# SLForge Inspector — input and report formats

Status: IMPLEMENTED (offline, synthetic). Nothing here is a production
telemetry contract or a runtime wire format. `reportVersion` and
`schemaVersion` are 1.

The inspector is offline tooling: it reads NDJSON text and writes JSON and
Markdown reports. It never imports SLForge runtime code, never loads plugins
and never contacts a game, server or the network.

Usage, boundary and test instructions are in [README.md](README.md).

## 1. Input: NDJSON event records

One JSON object per line, UTF-8 (a leading byte-order mark is tolerated).
Blank lines and lines whose first non-space character is `#` are ignored. Non-finite JSON constants (`NaN`, `Infinity`,
`-Infinity`) are rejected because they are not valid JSON.

### Envelope

| Field | Type | Required | Rules |
|---|---|---|---|
| `schemaVersion` | integer | yes | Must be `1`. |
| `record` | string | yes | One of the record types in the catalogue below. |
| `seq` | integer >= 0 | no | Source order. Must be unique **within one input file**. |
| `tsMicros` | integer | no | Optional source timestamp, passed through only in the record. |
| `tick` | integer | no | Tick at which the record happened. |

`seq` is scoped to a file: each `--input` file is an independent event
stream, so every file may start at `seq: 1`. Duplicate `seq` within one file is
reported as a problem; both records are kept and ordered by their physical line
position. The report orders records by **input order** (files in the order
given, then lines in file order), not by `seq`.

Unknown extra fields are accepted and do not appear in a report.

### Validation behaviour

Validation is tolerant so that one bad line does not hide the rest of the
input. Every problem is listed in the report's `problems` view, and strict mode
(`--strict`) turns any problem into exit code 3.

| Condition | Problem code | Record used in views? |
|---|---|---|
| Line is not valid JSON / contains a non-finite number | `invalid-json` | no (line not decoded) |
| Line is JSON but not an object | `invalid-record` | no |
| `record` is missing or not a string | `missing-record` | no |
| `schemaVersion` is missing | `missing-schema-version` | yes, if the rest is valid |
| `schemaVersion` is not 1 | `unsupported-schema-version` | no |
| `seq` is not a non-negative integer | `invalid-field` | yes, `seq` is ignored |
| `tsMicros` is not an integer | `invalid-field` | yes, `tsMicros` is ignored |
| `seq` duplicates an earlier line in the same file | `duplicate-seq` | yes, both records |
| `record` is not a known type | `unknown-record` | no; counted in `unknownRecords` |
| Required field missing / not a string | `invalid-field` | no |
| An enum or numeric field is invalid | `invalid-field` | no |

The first problem found for a line is reported; a line is not reported twice.

### Common field rules

* Enum values are case-sensitive and are checked only when the field is
  present, unless the field is required.
* Integer fields: `tick`, `dueAtTick`, `intervalTicks`, `queueDepth`,
  `durationTicks` (and envelope `seq`, `tsMicros`). Booleans are not integers.
  `intervalTicks`, `queueDepth` and `durationTicks` must be >= 0.
* `durationMs` is the only non-integer numeric field: a finite number >= 0,
  in milliseconds.
* `scope`, `kind`, `reason`, `message`, `label`, `token`, `target`, `command`
  and `eventType` are free-form strings; their vocabulary is owned by the
  producer and is not constrained here.

### Record catalogue

Required fields are validated as non-empty strings (any string, including an
empty one, is accepted; absent or non-string is a problem). Optional fields
are listed only when a view reads them; anything else is ignored.

| `record` | Required fields | Optional fields read | Enum rules |
|---|---|---|---|
| `plugin` | `pluginId` | `state`, `tick` | `state`: loaded / unloaded / reloaded |
| `plugin.registered` | `pluginId` | `tick` | implied state `loaded` |
| `plugin.unloaded` | `pluginId` | `tick` | implied state `unloaded` |
| `plugin.reloaded` | `pluginId` | `tick` | implied state `reloaded` |
| `plugin.operationFailed` | `pluginId`, `operation`, `reason` | `target`, `tick` | — |
| `generation` | `generationId`, `pluginId`, `state` | `tick`, `loadedAtTick`, `unloadedAtTick` | `state`: loaded / unloaded / reloaded |
| `subscription` | `subscriptionId`, `action`, `pluginId` | `eventType`, `tick`, `reason` | `action`: register / unregister |
| `call.scheduled` | `pluginId`, `callback` | `tick` | — |
| `call.executed` | `pluginId`, `callback`, `outcome` | `tick` | `outcome`: executed / skippedStale / skippedInvalidToken / rejected |
| `call.succeeded` | `pluginId`, `callback` | `tick` | — |
| `call.failed` | `pluginId`, `callback` | `reason`, `tick` | — |
| `callback.completed` | `pluginId`, `callback` | `durationMs`, `tick` | — |
| `callback.exception` | `pluginId`, `callback`, `exceptionType` | `message`, `tick` | — |
| `commandQueue` | `pluginId` | `command`, `action`, `queueDepth`, `reason`, `tick` | `action`: enqueued / completed / failed / cancelled / skipped |
| `timer.registered` | `pluginId`, `timerId` | `dueAtTick`, `intervalTicks`, `callback`, `scope`, `token`, `label`, `tick` | — |
| `timer.cancelled` | `pluginId`, `timerId` | `reason`, `tick` | — |
| `staleHandle` | `pluginId`, `handleId` | `kind`, `generationId`, `reason`, `tick` | — |

A `generation` record may also carry `loadedAtTick` / `unloadedAtTick`.
`loadedAtTick` is used only when no loaded/reloaded record tick has been seen;
an explicit `unloadedAtTick` on an `unloaded` record is used as given (the
record's `tick` is the fallback when the explicit field is absent).

Example (one physical line):

```json
{"schemaVersion":1,"seq":11,"record":"callback.completed","pluginId":"alpha.plugin","callback":"OnPlayerDamaged","durationMs":1.2,"tick":11}
```

See `tools/slforge-inspector/fixtures/` for complete synthetic examples.

## 2. Output: report model (JSON)

Top level (keys in this order; every list and dynamic-key map has a fixed
order):

```json
{
  "reportVersion": 1,
  "tool": {"name": "slforge-inspector", "version": "1.0.0"},
  "title": "SLForge Inspector Report",
  "boundary": "Offline inspection of supplied synthetic/NDJSON data only. ...",
  "summary": {
    "records": 52,
    "recordTypes": {"call.executed": 7, "...": 0},
    "problems": 0,
    "unknownRecords": 0,
    "plugins": 2,
    "generations": 3
  },
  "plugins": {"available": true, "records": 3, "...": "..."},
  "generations": {},
  "unloadReload": {},
  "subscriptions": {},
  "calls": {},
  "exceptions": {},
  "commandQueues": {},
  "timers": {},
  "staleHandles": {},
  "failures": {},
  "problems": []
}
```

* `records` on a view is the number of input records that feed it (or that the
  view is derived from), not the number of items in a list. The exception is
  `staleHandles.records`, which counts `staleHandle` records only; the
  skipped-call and skipped-queue reference counters are reported separately
  in `references`.
* `problems` is a list of `{line, code, message}`. `line` is 1-based within the
  source file; message is prefixed with the source file name when the input
  came from a file. There are no absolute paths.
* `unknownRecords` is the count of records whose type is not known; they do not
  contribute to views.

### Availability rule

Each view has `"available": bool`. A view is available only when at least one
supporting record type was present in the input:

| View | Available when |
|---|---|
| `plugins` | any record carries a `pluginId` |
| `generations`, `unloadReload` | any `generation` record |
| `subscriptions` | any `subscription` record |
| `calls` | any call or callback record (`call.*`, `callback.*`) |
| `exceptions` | any `callback.exception` record |
| `commandQueues` | any `commandQueue` record |
| `timers` | any `timer.registered` / `timer.cancelled` record |
| `staleHandles` | any `staleHandle`, call/callback or `commandQueue` record |
| `failures` | any `call.failed`, `commandQueue` or `plugin.operationFailed` record |

When a view is unavailable, its numeric summary fields are `null`, its lists
are empty and Markdown prints `unavailable` (or an "Unavailable: ..." note);
neither format prints a fabricated zero. Measured zeroes inside an available
view (for example `failed: 0`) are real counts of a supplied stream.

### Views

**`plugins`** — `items` sorted by `pluginId`.

* `state`: latest state from `plugin` (its `state` field) and
  `plugin.registered|unloaded|reloaded` records in input order, or `null`.
* `stateTick`: tick of that latest state record.
* `generationId`: `generationId` of the latest `generation` record seen for
  the plugin, or `null`.
* `activeSubscriptions`: active subscriptions for the plugin, or `null` when
  the `subscriptions` view is unavailable.
* `byState`: counts keyed by state plus `"unknown"` for plugins with no state
  record; `null` when unavailable.

**`generations`** — one item per `generationId`, sorted by id.
`pluginId`, `state` (last record), `stateTick` (tick of last record),
`loadedAtTick` (tick of the most recent loaded/reloaded record, else
`loadedAtTick` from a record when no tick exists), `unloadedAtTick` (tick of
the most recent unloaded record), `reloadCount` (number of records with
`state: reloaded`), `events` (generation records for the id). `byState` maps
last state to count.

**`unloadReload`** — `unloadEvents` / `reloadEvents` count `generation` records
with state `unloaded` / `reloaded`; `byPlugin` lists those counts per plugin;
`unloadedGenerations` lists ids whose last state is `unloaded`. A reload that
creates a new generation is visible as an unload of the old id, a `loaded` (or
`reloaded`) record for the new id and a `plugin.reloaded` event.

**`subscriptions`** — one item per `subscriptionId`, sorted by id. `state` is
`active` when the latest action is `register`, `inactive` after `unregister`.
`registeredAtTick` / `unregisteredAtTick` come from the latest corresponding
action; `reason` from the latest unregister; `eventType` from the latest
record that supplies one. `active`, `inactive`, `byPlugin` (`active`/`inactive`
counts) and `byEventType` summarise them.

**`calls`** — call counters aggregated over the call/callback record types:

* `totals` and `byPlugin` (sorted by plugin) and `byCallback`: counts of
  `scheduled`, `executed`, `succeeded`, `failed`, `completed` and `exceptions`.
* `byCallback` items additionally carry `durationMs`; sorted by
  `(-executed, -failed, pluginId, callback)`.
* `durationMs` (overall and per callback): `{method, count, p50, p95, p99,
  missing}`. `count` is the number of `callback.completed` records that carry a
  `durationMs`; `missing` is the number of those records without one. No
  samples means p50/p95/p99 are `null`.

**`exceptions`** — grouped by `(pluginId, callback, exceptionType, message)`,
sorted by `(-count, pluginId, callback, exceptionType, message)`; `firstSeq` /
`lastSeq` are the `seq` values of the first and last occurrence (`null` when
absent); `total` is the sum of counts.

**`commandQueues`** — one item per plugin: action counts, `maxQueueDepth` /
`lastQueueDepth` over records that carry `queueDepth` (`null` when none),
`byCommand` (per command name, or `"(unspecified)"` when absent), and
`failures` grouped by `(command, reason)` for `action: failed`.

**`timers`** — one item per `(pluginId, timerId)`. `state` is determined by the
latest event type for the id in input order. Registration details
(`dueAtTick`, `intervalTicks`, `callback`, `scope`, `token`, `label`) come from
the latest `timer.registered`. `activeTimers` are the items in state
`registered`, sorted by `dueAtTick` (missing due ticks last) then ids.
`byState` has `registered` and `cancelled` counts. "Active" here means
"registered and not cancelled in the supplied stream"; no tick clock is
applied, so a timer whose due tick is in the past is not marked overdue.

**`staleHandles`** — `items` sorted by `(pluginId, handleId, tick, seq)`; plus
`references`: `callSkippedStale` (executed calls with outcome
`skippedStale`), and `commandQueueSkipped` (queue entries with action
`skipped`). Each reference is `null` when the corresponding record family is
absent.

**`failures`** — operation failure reasons, grouped by
`(pluginId, operation, target, reason)` and sorted by `(-count, pluginId,
operation, target, reason)`. Each item has `pluginId`, `operation`, `target`,
`reason`, `count`, `firstTick` and `lastTick` (from the first/last contributing
record). `total` is the number of failing events and `byOperation` maps
operation to count. Sources:

| Source | `operation` | `target` | `reason` |
|---|---|---|---|
| `call.failed` | `callback` | `callback` | `reason`, or `(unspecified)` |
| `commandQueue` with `action: failed` | `command` | `command` or `null` | `reason`, or `(unspecified)` |
| `plugin.operationFailed` | `operation` | `target` or `null` | `reason` |

`callback.exception` contributes to the `exceptions` view, not to `failures`.
`call.executed` outcomes `rejected` / `skippedInvalidToken` / `skippedStale`
are call counters; they have no reason field and are not listed here.

**`problems`** — the full validation problem list described above.

## 3. Percentile method: nearest-rank

Over the sorted samples `x[0..N-1]`, for percentile `p` in `[0, 100]`:

```
k     = ceil(p / 100 * N)          (integer arithmetic: (p * N + 99) // 100)
rank  = min(max(k, 1), N)          (1-based)
value = x[rank - 1]
```

The result is always an observed sample; no interpolation is used. It is
exact and reproducible across Python versions and for small fixture samples.

Example with samples `1.2, 2.4, 5.5` (`N = 3`):

| Percentile | rank | value |
|---|---|---|
| p50 | 2 | 2.4 |
| p95 | 3 | 5.5 |
| p99 | 3 | 5.5 |

Empty input has no percentile: JSON `null`, Markdown `unavailable`.

## 4. Markdown rendering

The Markdown report is a projection of the same report dict. It contains the
title, tool/version, boundary statement, summary, per-view tables, the
percentile-method note and the problem table. `null` cells are printed as
`unavailable`; cells escape `|` and collapse newlines; no timestamps, locale
formatting, absolute paths or random values are included. File output is UTF-8
with `\n` line endings.

## 5. Determinism

Given the same files in the same order, repeated runs produce byte-identical
JSON and Markdown. Ordering is:

* records: input order (files in command-line order, then line order);
* list views: stable ids (`pluginId`, `callback`, `generationId`, ...);
* count-ranked lists: descending count, then ids;
* dynamic maps: sorted keys;
* JSON object keys: fixed insertion order, two-space indentation, ASCII escapes;
* no wall clock, random value, locale, working directory or absolute path.

## 6. CLI contract

| Option | Meaning |
|---|---|
| `--input FILE` | NDJSON file; repeatable. |
| `--fixture-dir DIR` | Every `*.ndjson` directly in `DIR`, sorted by file name; repeatable. |
| `--json FILE` | Write JSON report; `-` writes it to stdout. |
| `--markdown FILE` | Write Markdown report; `-` writes it to stdout. |
| `--title TEXT` | Report title (default `SLForge Inspector Report`). |
| `--strict` | Fail with exit 3 if any input problem exists. |
| `--version` | Print tool version. |

With neither `--json` nor `--markdown`, the JSON report is written to stdout.
Exit codes: `0` success (with tolerant mode, problems are listed but do not
fail the run), `2` usage error / unreadable input / unwritable output, `3`
input problems under `--strict`.
