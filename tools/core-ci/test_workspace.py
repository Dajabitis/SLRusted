"""Contract tests for the metadata-only workspace gate."""
import importlib.util
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location("workspace_inventory", Path(__file__).with_name("workspace_inventory.py"))
workspace = importlib.util.module_from_spec(spec)
spec.loader.exec_module(workspace)


class WorkspaceTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.t = {"kind": ["lib"], "name": "sample", "src_path": str(self.root / "src/lib.rs"),
                  "test": True, "doctest": True}
        self.pkg = {"id": "sample#1", "name": "sample", "targets": [self.t]}
        self.m = {"workspace_members": ["sample#1"], "workspace_default_members": ["sample#1"],
                  "packages": [self.pkg]}
        self.rows = workspace.target_rows(self.m, self.root)
        self.baseline = "\n".join(sorted(self.rows.values())) + "\n"

    def test_source_stage_does_not_enroll_or_execute_and_flags_drift(self):
        blob = "a" * 40
        row = {"name": "clock", "category": "core", "source": "src/lib.rs", "line": 2, "blob": blob,
               "platforms": ["windows"], "reason": "Windows-only pure conversion"}
        key = "sample/lib/sample"
        result = workspace.stage_outside(self.rows, set(), {key: [row]}, {"src/lib.rs": blob})
        self.assertEqual(result["source_only_core_candidates"], {"linux": 0, "windows": 1})
        self.assertEqual(result["by_target"][key]["test_execution"], "NOT RUN")
        self.assertEqual(workspace.stage_outside(self.rows, set(), {key: [row]}, {})["by_target"][key]["coverage"],
                         "STALE SOURCE")
        self.assertEqual(workspace.stage_outside(self.rows, set(), {}, {})["by_target"][key]["coverage"],
                         "NO CASE CLASSIFICATION")
        with self.assertRaises(ValueError):
            workspace.stage_outside(self.rows, {key}, {key: [row]}, {"src/lib.rs": blob})
        with self.assertRaises(ValueError):
            workspace.stage_outside(self.rows, set(), {key: [row, row]}, {"src/lib.rs": blob})

    def test_graph_coverage_is_not_test_execution(self):
        r = workspace.compare(self.rows, self.baseline, set())
        self.assertEqual(r["status"], "TARGETS VERIFIED")
        self.assertEqual(r["outside_enrolled_native"], ["sample/lib/sample"])
        self.assertEqual(r["current_doctest_targets"], ["sample/lib/sample"])
        self.assertEqual(r["test_execution"], "NOT RUN")

    def test_drift_prevents_metadata_pass(self):
        self.t["required-features"] = ["fixture"]
        current = workspace.target_rows(self.m, self.root)
        r = workspace.compare(current, self.baseline, set())
        self.assertEqual(r["status"], "DRIFT")
        self.assertEqual(len(r["added_or_changed"]), 1)
        self.assertEqual(len(r["removed_or_changed"]), 1)
        self.assertEqual(workspace.compare(self.rows, self.baseline, {"missing/bin/missing"})["status"], "DRIFT")
        self.t["doctest"] = False
        self.assertNotEqual(workspace.target_rows(self.m, self.root), current)

    def test_duplicate_rows_are_rejected(self):
        self.pkg["targets"].append(dict(self.t))
        with self.assertRaises(ValueError):
            workspace.target_rows(self.m, self.root)
        with self.assertRaises(ValueError):
            workspace.compare(self.rows, self.baseline * 2, set())

    def test_external_source_is_not_silently_admitted(self):
        self.t["src_path"] = str(self.root.parent / "other.rs")
        with self.assertRaises(ValueError):
            workspace.target_rows(self.m, self.root)


if __name__ == "__main__":
    unittest.main()
