"""Synthetic-only tests of coverage accounting; never run product or Cargo."""
import copy
from contextlib import redirect_stdout
import hashlib
import io
import importlib.util
import json
from pathlib import Path
import tempfile
from unittest.mock import patch
import unittest

spec = importlib.util.spec_from_file_location("coverage", Path(__file__).with_name("ci-test-coverage.py"))
coverage = importlib.util.module_from_spec(spec)
spec.loader.exec_module(coverage)


def example():
    shared = dict(schema_version=1, commit="a" * 40, toolchain="rustc fixture 1", scope="fixture")
    ordinary = dict(package="fixture", package_manifest="crates/fixture/Cargo.toml",
                    target_kind=["lib"], target="fixture", observed_kind="unit", name="ordinary")
    external = dict(ordinary, name="external")
    ignored = dict(ordinary, name="ignored")
    doc = dict(ordinary, observed_kind="doc", name="documentation at line 12")
    only_windows = dict(ordinary, name="windows_only")
    def inventory(platform, rows):
        return dict(shared, platform=platform, listing_exit=0,
                    inventory_sha256=("b" if platform == "windows" else "c") * 64,
                    target_resolution="complete", unresolved=[],
                    doctest_coverage="complete", doctest_evidence="normalizer review",
                    normalizer=dict(producer_sha256="e" * 64, raw_receipt_sha256="f" * 64,
                                    review_evidence="normalizer independently reviewed"),
                    rows=[dict(row, ignored=row == ignored, ignore_evidence="source attribute review",
                               **({"doc_evidence": "doc source review"} if row == doc else {}))
                          for row in rows])
    def disposition(classification, is_ignored=False, present=True):
        return dict(
            availability="present" if present else "cfg_absent",
            availability_evidence="reviewed source and inventory",
            ignored=is_ignored if present else None,
            full=("explicit_ignored" if is_ignored else "required") if present else "not_applicable_cfg",
            core=("required" if classification == "synthetic" and not is_ignored else "not_selected")
                if present else "not_applicable_cfg",
        )
    rows = []
    for row, classification in [(ordinary, "synthetic"), (external, "trusted_fixture"),
                                (ignored, "synthetic"), (doc, "synthetic"),
                                (only_windows, "synthetic")]:
        rows.append(dict(row, classification=classification, source_sha256="d" * 64,
                         review_evidence="independent source review",
                         platforms={
                             p: disposition(classification, row == ignored,
                                            p == "windows" or row != only_windows)
                             for p in ("windows", "linux")
                         }))
    w = inventory("windows", [ordinary, external, ignored, doc, only_windows])
    l = inventory("linux", [ordinary, external, ignored, doc])
    pins = {i["platform"]: hashlib.sha256(json.dumps(i).encode("utf-8")).hexdigest() for i in (w, l)}
    m = dict(shared, inventory_sha256={i["platform"]: i["inventory_sha256"] for i in (w, l)},
             normalized_sha256=pins.copy(), normalizers={i["platform"]: copy.deepcopy(i["normalizer"])
                                                        for i in (w, l)}, rows=rows)
    return w, l, m, pins


class CoverageTest(unittest.TestCase):
    def assert_blocked(self, inputs, error):
        result = coverage.validate(*inputs)
        self.assertEqual("BLOCKED", result["classification_coverage"])
        self.assertIn(error, result["errors"])
        self.assertEqual("NOT_PERFORMED", result["test_execution"])
        self.assertEqual("NOT_EVALUATED", result["release_gate"])

    def test_exact_union_and_platform_dispositions(self):
        result = coverage.validate(*example())
        self.assertEqual("COMPLETE_FOR_SUPPLIED_SCOPE", result["classification_coverage"])
        self.assertEqual({}, result["errors"])
        self.assertEqual(5, result["counts"]["union_rows"])
        self.assertEqual(3, result["counts"]["windows_core_required"])
        self.assertEqual(2, result["counts"]["linux_core_required"])
        self.assertEqual(1, result["counts"]["linux_not_applicable_cfg"])
        self.assertEqual(1, result["counts"]["linux_explicit_ignored"])
        self.assertEqual("NOT_PERFORMED", result["test_execution"])
        self.assertEqual("NOT_EVALUATED", result["release_gate"])

    def test_duplicate_keys_in_each_document(self):
        for i, label in enumerate(("windows", "linux", "manifest")):
            with self.subTest(i=i):
                inputs = example()
                inputs[i]["rows"].append(copy.deepcopy(inputs[i]["rows"][0]))
                self.assert_blocked(inputs, label + "_duplicate")

    def test_new_unclassified_and_stale_classification(self):
        inputs = example()
        inputs[2]["rows"].pop()
        self.assert_blocked(inputs, "unclassified_rows")
        inputs = example()
        inputs[2]["rows"].append(dict(inputs[2]["rows"][0], name="stale"))
        self.assert_blocked(inputs, "absent_on_both_rows")

    def test_unknown_and_missing_review(self):
        inputs = example()
        inputs[2]["rows"][0]["classification"] = "unknown"
        self.assert_blocked(inputs, "unknown_classification")
        inputs = example()
        inputs[2]["rows"][0]["review_evidence"] = ""
        self.assert_blocked(inputs, "missing_review_evidence")

    def test_non_synthetic_cannot_enter_core_or_disappear_from_full(self):
        for gate, value in [("core", "required"), ("full", "not_selected")]:
            inputs = example()
            inputs[2]["rows"][1]["platforms"]["linux"][gate] = value
            self.assert_blocked(inputs, "linux_disposition_conflict")

    def test_ignored_requires_explicit_full_and_exact_bool(self):
        inputs = example()
        inputs[2]["rows"][2]["platforms"]["windows"]["full"] = "required"
        self.assert_blocked(inputs, "windows_disposition_conflict")
        inputs = example()
        inputs[1]["rows"][0]["ignored"] = 0
        self.assert_blocked(inputs, "linux_ignore_unknown")
        inputs = example()
        inputs[2]["rows"][0]["platforms"]["linux"]["ignored"] = 0
        self.assert_blocked(inputs, "linux_disposition_conflict")

    def test_cfg_absence_explicit_and_never_waives_a_present_test(self):
        inputs = example()
        inputs[2]["rows"][4]["platforms"]["linux"]["availability_evidence"] = ""
        self.assert_blocked(inputs, "linux_availability_evidence_missing")
        inputs = example()
        inputs[2]["rows"][0]["platforms"]["linux"] = inputs[2]["rows"][4]["platforms"]["linux"]
        self.assert_blocked(inputs, "linux_disposition_conflict")

    def test_same_commit_toolchain_scope_and_raw_hash(self):
        for key in ("commit", "toolchain", "scope"):
            inputs = example()
            inputs[1][key] = "different"
            self.assert_blocked(inputs, "linux_identity_mismatch")
        inputs = example()
        inputs[1]["inventory_sha256"] = "f" * 64
        self.assert_blocked(inputs, "linux_inventory_hash_mismatch")

    def test_ambiguous_target_unresolved_and_doctests(self):
        inputs = example()
        inputs[0]["rows"].append(dict(inputs[0]["rows"][0], package="ambiguous", name="extra"))
        self.assert_blocked(inputs, "windows_ambiguous_package")
        inputs = example()
        inputs[0]["unresolved"] = ["ambiguous target"]
        self.assert_blocked(inputs, "windows_unresolved_inventory")
        inputs = example()
        inputs[1]["doctest_coverage"] = "unknown"
        self.assert_blocked(inputs, "linux_doctest_coverage_unknown")
        inputs = example()
        inputs[1]["doctest_coverage"] = "none_verified"
        self.assert_blocked(inputs, "linux_doctest_claim_conflict")

    def test_normalizer_and_explicit_source_evidence(self):
        inputs = example()
        inputs[0]["normalizer"]["raw_receipt_sha256"] = "0" * 64
        self.assert_blocked(inputs, "windows_normalizer_provenance_mismatch")
        inputs = example()
        inputs[0]["rows"][0]["ignore_evidence"] = ""
        self.assert_blocked(inputs, "windows_ignore_unknown")
        inputs = example()
        inputs[1]["rows"][3]["doc_evidence"] = ""
        self.assert_blocked(inputs, "linux_doc_source_evidence_missing")

    def test_cli_exact_bytes_and_parse_errors_are_fail_closed(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            paths = [root / name for name in ("windows.json", "linux.json", "manifest.json")]
            for path, obj in zip(paths, example()[:3]):
                path.write_bytes(json.dumps(obj).encode("utf-8"))

            def invoke():
                out = io.StringIO()
                with patch("sys.argv", ["ci-test-coverage.py", *map(str, paths)]), redirect_stdout(out):
                    rc = coverage.main()
                return rc, json.loads(out.getvalue())

            rc, result = invoke()
            self.assertEqual(0, rc)
            self.assertEqual("COMPLETE_FOR_SUPPLIED_SCOPE", result["classification_coverage"])
            # Semantically identical JSON, different exact bytes: reject.
            paths[0].write_bytes(paths[0].read_bytes() + b" ")
            rc, result = invoke()
            self.assertEqual(1, rc)
            self.assertIn("windows_normalized_hash_mismatch", result["errors"])
            paths[0].write_bytes(b'{"private-marker":')
            rc, result = invoke()
            self.assertEqual(1, rc)
            self.assertEqual({"invalid_input": 1}, result["errors"])
            self.assertNotIn("private-marker", json.dumps(result))

    def test_strict_json_and_report_contains_no_test_names(self):
        with tempfile.TemporaryDirectory() as folder:
            p = Path(folder) / "fixture.json"
            p.write_text('{"same":1,"same":2}', encoding="utf-8")
            with self.assertRaises(ValueError):
                coverage.read_json(p)
        inputs = example()
        inputs[0]["rows"][0]["name"] = "UNCLASSIFIED_PRIVATE_MARKER"
        result = coverage.validate(*inputs)
        self.assertEqual("BLOCKED", result["classification_coverage"])
        self.assertNotIn("UNCLASSIFIED_PRIVATE_MARKER", json.dumps(result))


if __name__ == "__main__":
    unittest.main()
