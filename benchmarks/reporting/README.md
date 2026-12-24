# Benchmark reporting

Status: **tooling present and statically checked; no benchmark result exists**. Every case in this
repository remains `NOT RUN` and `NOT COMPARABLE`, so the tooling currently produces no metrics.

This directory contains the raw-result schema, a Python 3 standard-library reporting tool, and
synthetic-only unit tests. It never creates a measurement and never turns `NOT RUN`, `INVALID` or
synthetic data into a performance number.

## Files

| File | Purpose |
| --- | --- |
| `schema/raw-result.schema.json` | Structural JSON Schema for one raw-result envelope. |
| `bench_report.py` | CLI: `validate`, `summary`, `compare`, `manifests`. Python 3.10+, stdlib only. |
| `tests/test_bench_report.py` | Synthetic-only tooling tests (`unittest`). Not benchmark data. |
| `../../docs/bench/REPORTING.md` | Full reporting protocol and guard rationale. |

## Quick commands

Run from the repository root:

```powershell
python benchmarks/reporting/bench_report.py manifests
python benchmarks/reporting/bench_report.py validate <raw-result.json>
python benchmarks/reporting/bench_report.py summary <raw-result.json>
python benchmarks/reporting/bench_report.py compare --legacy <legacy.json> --nextgen <nextgen.json>
```

Synthetic tooling tests:

```powershell
python benchmarks/reporting/tests/test_bench_report.py
```

No command above runs a benchmark or requires a .NET build.

## Guards at a glance

The reportable unit is one raw-result envelope for one cell `(caseId, lane, phase)`. Every
envelope must pass structural and semantic validation, including a canonical `inputsDigest` of
the inputs. `MEASURED` requires real per-batch samples, `sampleGranularity == "per-batch"`,
`len(samples) == repetitions * ceil(measuredOps / batchOps)`, `sum(samples[].ops) == measuredOps *
repetitions`, an `allocationsKind`, and a non-empty `coldContract` for cold-phase results;
`NOT RUN` requires `samples == []` and a `notRunReason`; `INVALID` requires an
`invalidReason`. Synthetic envelopes are rejected unless the test harness explicitly opts in.

`summary` refuses `NOT RUN` and `INVALID` results (exit code 3). `compare` requires two real
`MEASURED` results with matching case, phase, inputs, digest, environment fingerprint and
sampling parameters. It never merges cold and warm, never trims samples, and only emits a
regression/improvement verdict when both a threshold and a minimum sample count are supplied.

## Synthetic test data is not evidence

The unit tests invent ns/op values to exercise the tooling. Those constants must never be
reported, quoted or reused as SLForge measurements. See
[`../../docs/bench/REPORTING.md`](../../docs/bench/REPORTING.md).
