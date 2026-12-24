# Benchmark reporting protocol

State: **IMPLEMENTED + STATIC VERIFIED; ALL BENCHMARK CASES NOT RUN; NO MEASUREMENT PRODUCED.**

This document defines the raw-result envelope, the reporting tool, and the guards that keep
`NOT RUN`, `INVALID` and synthetic data from becoming performance claims. It applies to every
domain (`event`, `interop`, `scheduler`, `lifecycle`).

## 1. What the tooling is allowed to do

- Validate raw-result envelopes produced by benchmark harnesses.
- Compute derived metrics only from a real `MEASURED` envelope.
- Refuse comparisons that are not like-for-like.
- Statically check scenario manifests.

It never runs code under test, never creates samples, never estimates a missing value, and
never fills a `NOT RUN` cell. Today every manifest case is `NOT RUN` and `NOT COMPARABLE`, so
the reporting tool has no reportable result to print.

Raw result files belong outside the tracked tree (for example an operator-private directory under
`D:\SLRusted-Coordination\`). This branch contains no raw benchmark results.

## 2. Raw-result envelope

One file is one cell `(caseId, lane, phase)`.

| Field | Meaning |
| --- | --- |
| `schemaVersion` | `1`. |
| `suite` | `slforge-bench`. |
| `caseId`, `domain`, `lane`, `phase` | Fixed identity. `lane` is `legacy` or `nextgen`; `phase` is `cold` or `warm`. |
| `status` | `MEASURED`, `INVALID` or `NOT RUN`; see section 3. |
| `notRunReason` | Non-empty for `NOT RUN`; must be absent/empty for `MEASURED`. |
| `invalidReason` | Non-empty for `INVALID`. |
| `comparability` | Optional object with `status` and `reason`. A `NOT COMPARABLE` envelope may not be `MEASURED`. |
| `inputs` | Fixed case inputs, as an object. |
| `inputsDigest` | Canonical SHA-256 of `inputs` (section 4). |
| `environment` | Runtime fingerprint: `os`, `arch`, `processArch`, `runtime`, `processorCount`, `processId`, `commandLine`, `jit`, `gc`. |
| `targets` | Requested lane, entry point, operation and source reference. |
| `recordedProductionTypes` | Map of symbolic name to the real production type referenced by the harness. |
| `warmupOps`, `measuredOps`, `batchOps`, `repetitions` | Sampling parameters from `benchmarks/configs/defaults.json`. |
| `samples` | Array of `{ops, elapsedNs, allocatedBytes}`; empty for `NOT RUN`. |
| `allocationsKind` | `thread-net` or `process-total` for `MEASURED`; null/absent otherwise. |
| `notes` | Free text; never a substitute for `notRunReason` or `invalidReason`. |
| `synthetic` | True only for tooling fixtures; rejected as evidence unless explicitly opted in. |

The JSON Schema at
[`benchmarks/reporting/schema/raw-result.schema.json`](../../benchmarks/reporting/schema/raw-result.schema.json)
covers structure. The Python tool additionally enforces the semantic guards below.

## 3. Status semantics

- **`NOT RUN`** — no measurement exists. Requires `notRunReason` and `samples: []`. The reporting
  tool exits with code 3 and prints no metric.
- **`INVALID`** — a run was attempted but is rejected (for example a failed integration check or a
  contaminated lane). Requires `invalidReason`; produces no metric and cannot be compared.
- **`MEASURED`** — a real, authorized run produced retained per-batch samples. Requires
  `sampleGranularity == "per-batch"`, `len(samples) == repetitions * ceil(measuredOps / batchOps)`,
  `sum(samples[].ops) == measuredOps * repetitions`, each `samples[].ops <= batchOps`,
  `allocationsKind`, a non-empty `coldContract` for cold-phase results, and no `NOT COMPARABLE`
  marker. Only this status may yield numbers.

A harness must not emit `MEASURED` on this branch. Changing a case from `NOT RUN` requires a real
authorized run, the heavy slot, and an accepted comparability review.

## 4. Canonical inputs digest

`inputsDigest = "sha256:" + lowercase hex(SHA-256(UTF-8(canonical JSON of inputs)))`, where
canonical JSON:

- object keys are sorted ascending by ordinal (code-point) order;
- no insignificant whitespace (`separators=(",", ":")` in Python);
- arrays keep their order;
- non-ASCII characters are emitted as UTF-8, not `\u` escapes.

Reference Python implementation:

```python
json.dumps(inputs, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
```

The C# harnesses compute the same bytes with `Utf8JsonWriter` and
`JavaScriptEncoder.UnsafeRelaxedJsonEscaping`, sorting object properties with
`StringComparer.Ordinal`. The lifecycle, event, interop and scheduler harnesses all use this
algorithm. This replaces the earlier lifecycle non-canonical digest; existing lifecycle raw
results, if any exist outside this tree, must be recomputed before comparison rather than
patched.

The digest binds the exact inputs. Two results with the same case ID but different inputs are not
the same case.

## 5. Metrics (MEASURED only)

For a validated `MEASURED` envelope with per-sample values `ns_i = elapsedNs_i / ops_i`:

- **p50 / p95 / p99** — nearest-rank over the per-sample `ns_i`. For percentile `P`, the rank is
  `ceil(P/100 * n)` (1-based), and that order statistic is reported. Samples are **not** trimmed,
  winsorised or filtered.
- **throughput** — `sum(ops) / sum(elapsedNs) * 1e9` operations per second.
- **allocated bytes per operation** — `sum(allocatedBytes) / sum(ops)`.
- **sample count** — the number of retained samples; required before any verdict.

The tool reports unit `ns/op over per-sample ns/op` for percentiles. Cold and warm phases are
separate cells and are never pooled or merged.

## 6. Comparison guards

`compare` first validates both envelopes, then requires:

1. Both sides are `MEASURED` (not `NOT RUN`, not `INVALID`).
2. Neither side is synthetic unless the test harness explicitly opts in.
3. Neither side is marked `NOT COMPARABLE`.
4. Baseline `lane` is `legacy`; candidate `lane` is `nextgen`.
5. Equal `suite`, `caseId`, `domain`, `phase`, `inputs` (deep equality), `inputsDigest`,
   `warmupOps`, `measuredOps`, `batchOps`, `repetitions` and `allocationsKind`.
6. Equal environment fingerprint: `os`, `arch`, `processArch`, `runtime`, `processorCount`,
   `jit`, `gc`. `processId` and `commandLine` are expected to differ and are excluded from the
   fingerprint, but remain in each raw result.

Any mismatch is refused with exit code 1; no partial comparison is printed.

A numeric verdict is produced only when **both** `--threshold-pct` and `--min-samples` are
supplied. The primary metric is p50 latency: `delta% = (nextgen p50 - legacy p50) / legacy p50 *
100`. Above `+threshold` is a regression; below `-threshold` is an improvement; otherwise within
threshold. If either side has fewer than `min-samples` samples, the verdict is
`INSUFFICIENT SAMPLES`. Without both options the output is explicitly `DESCRIPTIVE ONLY`.

A cold cell is only ever compared with a cold cell of the same case; likewise warm with warm.

## 7. Manifest static guard

`manifests` checks every `benchmarks/<domain>/scenarios.json`:

- root domain matches the directory and is a known domain;
- root and all cases are `NOT RUN` and `NOT COMPARABLE`;
- every case has a unique `caseId`, both lanes with `target`, `source` and `operation`, and an
  `inputs` object;
- no case contains `MEASURED`, `elapsedNs`, `samples`, throughput or allocation result fields.

It reports `measuredCases: 0`. A non-zero count is an error and no measurement may be cited.

## 8. CLI reference

`benchmarks/reporting/bench_report.py` (Python 3.10+, standard library only):

| Command | Behaviour | Exit codes |
| --- | --- | --- |
| `validate <files...>` | Envelope validation. | 0 all valid, 1 any invalid. |
| `summary <file>` | Metrics for one `MEASURED` result; refuses others. | 0 printed, 3 not reportable, 1 invalid. |
| `compare --legacy <file> --nextgen <file> [--threshold-pct N --min-samples N] [--json|--markdown]` | Guarded pair comparison. | 0 comparison printed, 3 not reportable, 1 guard failure. |
| `manifests [--root DIR] [--json]` | Static manifest scan. | 0 clean, 1 problems. |

`--json` output from `summary` and `compare` is machine-readable. Exit code 3 is the explicit
"no evidence" result and must not be treated as success-with-zero-performance.

## 9. Synthetic fixtures

[`benchmarks/reporting/tests/test_bench_report.py`](../../benchmarks/reporting/tests/test_bench_report.py)
uses invented values solely to test nearest-rank, throughput, allocation aggregation, digest
checks, comparison guards, verdict thresholds and CLI exit codes. Those values are not SLForge
measurements and must never be reported as such. The tool rejects synthetic envelopes as evidence
unless a test passes the explicit opt-in.

## 10. Remaining gaps

- No raw result exists, so no schema example is populated with real data.
- The reporting tool has no benchmark-run integration and must not be wired to produce numbers
  until the heavy slot and comparability reviews permit.
- Lifecycle raw results from before this change use the old non-canonical digest and would need
  regeneration; there are none in this tree.
- The reporting tool uses JSON Schema only as documentation; runtime validation is the Python
  guard, not a JSON Schema library.
