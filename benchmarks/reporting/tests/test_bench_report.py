"""Synthetic-only tests for the SLForge benchmark reporting tool.

Every sample value in this file is an invented test fixture. These are tooling
tests, not benchmark results; they must never be cited as SLForge performance.
"""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import bench_report as report  # noqa: E402

ENV = {
    "os": "synthetic-test-os",
    "arch": "X64",
    "processArch": "X64",
    "runtime": "synthetic-test-runtime",
    "processorCount": 4,
    "processId": 1,
    "commandLine": ["synthetic-test"],
    "jit": {"tieredCompilation": "0"},
    "gc": {"serverGc": "0"},
}
INPUTS = {"handlerCount": 1, "seed": 1}


def not_run(**overrides):
    document = {
        "schemaVersion": 1,
        "suite": "slforge-bench",
        "caseId": "synthetic-not-run",
        "domain": "event",
        "lane": "legacy",
        "phase": "cold",
        "status": "NOT RUN",
        "notRunReason": "synthetic test fixture; no measurement exists",
        "inputs": dict(INPUTS),
        "inputsDigest": report.compute_inputs_digest(INPUTS),
        "environment": dict(ENV),
        "warmupOps": 0,
        "measuredOps": 20480,
        "batchOps": 256,
        "repetitions": 9,
        "samples": [],
    }
    document.update(overrides)
    return document


def measured(*, lane="legacy", phase="warm", ns_values=None, inputs=None, synthetic=False, **overrides):
    ns_values = ns_values if ns_values is not None else [1, 2, 3, 4, 5, 6, 7, 8, 9]
    inputs = dict(INPUTS) if inputs is None else inputs
    # Per-batch samples: one 1000-op batch per value, a single repetition.
    batch_ops = 1000
    samples = [
        {"ops": batch_ops, "elapsedNs": value * 1000, "allocatedBytes": 100}
        for value in ns_values
    ]
    document = {
        "schemaVersion": 1,
        "suite": "slforge-bench",
        "caseId": "synthetic-measured-case",
        "domain": "event",
        "lane": lane,
        "phase": phase,
        "status": "MEASURED",
        "inputs": inputs,
        "inputsDigest": report.compute_inputs_digest(inputs),
        "environment": dict(ENV),
        "warmupOps": 2000,
        "measuredOps": batch_ops * len(ns_values),
        "batchOps": batch_ops,
        "repetitions": 1,
        "sampleGranularity": "per-batch",
        "coldContract": "synthetic cold contract; first per-batch sample is the cold sample",
        "allocationsKind": "thread-net",
        "samples": samples,
    }
    if synthetic:
        document["synthetic"] = True
    document.update(overrides)
    return document


class ValidationTests(unittest.TestCase):
    def test_not_run_is_valid(self):
        report.validate_result(not_run())

    def test_not_run_with_samples_is_rejected(self):
        document = not_run()
        document["samples"] = [{"ops": 1, "elapsedNs": 1, "allocatedBytes": 0}]
        with self.assertRaisesRegex(report.GuardError, "empty 'samples'"):
            report.validate_result(document)

    def test_not_run_without_reason_is_rejected(self):
        document = not_run()
        del document["notRunReason"]
        with self.assertRaisesRegex(report.GuardError, "notRunReason"):
            report.validate_result(document)

    def test_invalid_without_reason_is_rejected(self):
        document = not_run(status="INVALID")
        with self.assertRaisesRegex(report.GuardError, "invalidReason"):
            report.validate_result(document)

    def test_measured_requires_samples(self):
        document = measured()
        document["samples"] = []
        with self.assertRaisesRegex(report.GuardError, "at least one sample"):
            report.validate_result(document)

    def test_measured_requires_repetition_count(self):
        document = measured()
        document["repetitions"] = 8
        with self.assertRaisesRegex(report.GuardError, "batchesPerRepetition"):
            report.validate_result(document)

    def test_repetition_aggregate_sample_is_rejected(self):
        # REV-0605: one aggregate sample per repetition is not the documented
        # per-batch denominator and must not validate as a measurement.
        document = measured()
        document["measuredOps"] = 9 * 1000
        document["batchOps"] = 1000
        document["repetitions"] = 9
        with self.assertRaisesRegex(report.GuardError, "batchesPerRepetition"):
            report.validate_result(document)

    def test_retained_ops_must_match_denominator(self):
        document = measured()
        document["samples"][0]["ops"] = 999
        document["samples"][1]["ops"] = 999
        with self.assertRaisesRegex(report.GuardError, "sum\\(samples\\[\\]\\.ops\\)"):
            report.validate_result(document)

    def test_missing_sample_granularity_is_rejected(self):
        document = measured()
        del document["sampleGranularity"]
        with self.assertRaisesRegex(report.GuardError, "sampleGranularity"):
            report.validate_result(document)

    def test_cold_requires_explicit_contract(self):
        document = measured(phase="cold")
        del document["coldContract"]
        with self.assertRaisesRegex(report.GuardError, "coldContract"):
            report.validate_result(document)

    def test_measured_requires_allocations_kind(self):
        document = measured()
        del document["allocationsKind"]
        with self.assertRaisesRegex(report.GuardError, "allocationsKind"):
            report.validate_result(document)

    def test_zero_elapsed_sample_is_rejected(self):
        document = measured()
        document["samples"][0]["elapsedNs"] = 0
        with self.assertRaisesRegex(report.GuardError, "elapsedNs"):
            report.validate_result(document)

    def test_inputs_digest_mismatch_is_rejected(self):
        document = measured()
        document["inputsDigest"] = "sha256:" + "0" * 64
        with self.assertRaisesRegex(report.GuardError, "inputsDigest"):
            report.validate_result(document)

    def test_synthetic_requires_explicit_opt_in(self):
        with self.assertRaisesRegex(report.GuardError, "synthetic"):
            report.validate_result(measured(synthetic=True))
        report.validate_result(measured(synthetic=True), allow_synthetic=True)

    def test_not_comparable_cannot_be_measured(self):
        document = measured()
        document["comparability"] = {"status": "NOT COMPARABLE", "reason": "synthetic fixture"}
        with self.assertRaisesRegex(report.GuardError, "NOT COMPARABLE"):
            report.validate_result(document)


class MetricTests(unittest.TestCase):
    def test_nearest_rank_matches_definition(self):
        values = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]
        self.assertEqual(report.nearest_rank(values, 50), 5.0)
        self.assertEqual(report.nearest_rank(values, 95), 9.0)
        self.assertEqual(report.nearest_rank(values, 99), 9.0)

    def test_metrics_from_measured_only(self):
        metrics = report.compute_metrics(measured())
        self.assertEqual(metrics["sampleCount"], 9)
        self.assertEqual(metrics["percentiles"]["p50"], 5.0)
        self.assertEqual(metrics["percentiles"]["p95"], 9.0)
        self.assertEqual(metrics["percentiles"]["p99"], 9.0)
        self.assertEqual(metrics["throughputOpsPerSecond"], 200000000.0)
        self.assertEqual(metrics["allocatedBytesPerOp"], 0.1)

    def test_not_run_produces_no_metrics(self):
        with self.assertRaises(report.NotReportable):
            report.compute_metrics(not_run())

    def test_invalid_produces_no_metrics(self):
        document = not_run(status="INVALID", invalidReason="synthetic invalid fixture")
        with self.assertRaises(report.NotReportable):
            report.compute_metrics(document)

    def test_synthetic_metrics_need_opt_in(self):
        with self.assertRaisesRegex(report.GuardError, "synthetic"):
            report.compute_metrics(measured(synthetic=True))
        metrics = report.compute_metrics(measured(synthetic=True), allow_synthetic=True)
        self.assertTrue(metrics["synthetic"])


class ComparisonTests(unittest.TestCase):
    def test_not_run_pair_is_refused(self):
        with self.assertRaises(report.NotReportable):
            report.compare_results(not_run(), not_run(lane="nextgen"))

    def test_synthetic_pair_is_refused_without_opt_in(self):
        legacy = measured(synthetic=True)
        nextgen = measured(lane="nextgen", ns_values=[2, 3, 4, 5, 6, 7, 8, 9, 10], synthetic=True)
        with self.assertRaisesRegex(report.GuardError, "synthetic"):
            report.compare_results(legacy, nextgen)
        result = report.compare_results(legacy, nextgen, allow_synthetic=True)
        self.assertEqual(result["guards"]["notSynthetic"], False)

    def test_phase_mismatch_is_refused(self):
        legacy = measured(phase="cold")
        nextgen = measured(lane="nextgen", phase="warm")
        with self.assertRaisesRegex(report.GuardError, "phase"):
            report.compare_results(legacy, nextgen)

    def test_input_mismatch_is_refused(self):
        legacy = measured()
        nextgen = measured(lane="nextgen", inputs={"handlerCount": 2, "seed": 1})
        with self.assertRaisesRegex(report.GuardError, "inputs"):
            report.compare_results(legacy, nextgen)

    def test_environment_mismatch_is_refused(self):
        legacy = measured()
        nextgen = measured(lane="nextgen")
        nextgen["environment"] = dict(ENV)
        nextgen["environment"]["processorCount"] = 8
        with self.assertRaisesRegex(report.GuardError, "environment"):
            report.compare_results(legacy, nextgen)

    def test_swapped_lanes_are_refused(self):
        with self.assertRaisesRegex(report.GuardError, "legacy lane"):
            report.compare_results(measured(lane="nextgen"), measured())

    def test_verdict_requires_both_threshold_and_min_samples(self):
        legacy = measured()
        nextgen = measured(lane="nextgen", ns_values=[2, 3, 4, 5, 6, 7, 8, 9, 10])
        with self.assertRaisesRegex(report.GuardError, "both --threshold-pct and --min-samples"):
            report.compare_results(legacy, nextgen, threshold_pct=10)

        result = report.compare_results(legacy, nextgen, threshold_pct=10, min_samples=9)
        self.assertEqual(result["candidateMinusBaselineP50Percent"], 20.0)
        self.assertTrue(result["verdict"].startswith("REGRESSION"))

    def test_within_threshold_and_insufficient_samples(self):
        legacy = measured()
        nextgen = measured(lane="nextgen", ns_values=[2, 3, 4, 5, 6, 7, 8, 9, 10])
        within = report.compare_results(legacy, nextgen, threshold_pct=25, min_samples=9)
        self.assertEqual(within["verdict"], "WITHIN THRESHOLD")
        insufficient = report.compare_results(legacy, nextgen, threshold_pct=25, min_samples=10)
        self.assertTrue(insufficient["verdict"].startswith("INSUFFICIENT SAMPLES"))

    def test_descriptive_only_without_verdict_inputs(self):
        legacy = measured()
        nextgen = measured(lane="nextgen", ns_values=[2, 3, 4, 5, 6, 7, 8, 9, 10])
        result = report.compare_results(legacy, nextgen)
        self.assertTrue(result["verdict"].startswith("DESCRIPTIVE ONLY"))
        self.assertEqual(result["guards"]["coldWarmSeparated"], True)


class ManifestGuardTests(unittest.TestCase):
    def test_real_manifests_are_all_not_run(self):
        benchmarks_root = Path(__file__).resolve().parents[2]
        result = report.check_manifests(benchmarks_root)
        self.assertEqual(result["errors"], [])
        self.assertEqual(result["measuredCases"], 0)
        self.assertGreaterEqual(result["manifestCount"], 4)
        self.assertGreaterEqual(result["caseCount"], 20)

    def test_measured_manifest_is_rejected(self):
        with tempfile.TemporaryDirectory() as temp:
            domain_dir = Path(temp) / "event"
            domain_dir.mkdir()
            manifest = not_run()
            manifest["cases"] = [{"caseId": "c", "status": "MEASURED", "comparability": {"status": "NOT COMPARABLE"}}]
            (domain_dir / "scenarios.json").write_text(json.dumps(manifest), encoding="utf-8")
            result = report.check_manifests(temp)
            self.assertTrue(result["errors"])


class CliTests(unittest.TestCase):
    def _write(self, directory, name, document):
        path = Path(directory) / name
        path.write_text(json.dumps(document), encoding="utf-8")
        return str(path)

    def test_validate_and_summary_exit_codes(self):
        with tempfile.TemporaryDirectory() as temp:
            not_run_path = self._write(temp, "not-run.json", not_run())
            self.assertEqual(report.main(["validate", not_run_path]), 0)
            self.assertEqual(report.main(["summary", not_run_path]), 3)

            measured_path = self._write(temp, "measured.json", measured(synthetic=True))
            self.assertEqual(report.main(["validate", measured_path]), 1)

    def test_compare_not_run_is_refused(self):
        with tempfile.TemporaryDirectory() as temp:
            legacy = self._write(temp, "legacy.json", not_run())
            nextgen = self._write(temp, "nextgen.json", not_run(lane="nextgen"))
            self.assertEqual(
                report.main(["compare", "--legacy", legacy, "--nextgen", nextgen]), 3
            )


if __name__ == "__main__":
    unittest.main()
