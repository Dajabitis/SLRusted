"""CLI-level tests: exit codes and end-to-end runs on synthetic fixtures.

Run: python -I tools/version-diff/tests/test_cli.py
"""

from __future__ import annotations

import json
import importlib.util
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
TOOLS = HERE.parent.parent
FIXTURES = HERE / "fixtures"


def run_cli(script: Path, *args: str) -> subprocess.CompletedProcess:
    return subprocess.run(
        [sys.executable, "-I", str(script), *args],
        capture_output=True, text=True, encoding="utf-8", errors="replace",
    )


class CliTests(unittest.TestCase):
    def test_diff_identical_exit_zero(self):
        r = run_cli(TOOLS / "version-diff" / "diff.py", str(FIXTURES / "old"), str(FIXTURES / "old"))
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_diff_breaking_exit_one(self):
        r = run_cli(TOOLS / "version-diff" / "diff.py", str(FIXTURES / "old"), str(FIXTURES / "new"))
        self.assertEqual(r.returncode, 1, r.stderr)
        self.assertIn("BREAKING", r.stdout)

    def test_diff_json_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "diff.json"
            r = run_cli(TOOLS / "version-diff" / "diff.py", str(FIXTURES / "old"), str(FIXTURES / "new"),
                        "--json", str(out))
            self.assertEqual(r.returncode, 1)
            doc = json.loads(out.read_text(encoding="utf-8"))
            self.assertGreater(doc["counts"]["BREAKING"], 0)
            self.assertTrue(doc["breaking"][0]["rust_modules"])

    def test_diff_missing_schema_exit_two(self):
        with tempfile.TemporaryDirectory() as tmp:
            r = run_cli(TOOLS / "version-diff" / "diff.py", tmp, tmp)
            self.assertEqual(r.returncode, 2)

    def test_diff_one_missing_schema_also_exits_two(self):
        with tempfile.TemporaryDirectory() as tmp:
            r = run_cli(TOOLS / "version-diff" / "diff.py", str(FIXTURES / "old"), tmp)
            self.assertEqual(r.returncode, 2, r.stdout + r.stderr)

    def test_require_complete_rejects_missing_world_data(self):
        r = run_cli(TOOLS / "version-diff" / "diff.py", str(FIXTURES / "old"), str(FIXTURES / "old"), "--require-complete")
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("locker_anim.json", r.stderr)

    def test_update_report_rejects_one_missing_schema(self):
        with tempfile.TemporaryDirectory() as tmp:
            r = run_cli(TOOLS / "version-diff" / "update.py", "--report-only", tmp,
                        "--previous", str(FIXTURES / "old"))
            self.assertEqual(r.returncode, 2, r.stdout + r.stderr)

    def test_update_rejects_labels_that_escape_or_overwrite_world(self):
        spec = importlib.util.spec_from_file_location("version_update", TOOLS / "version-diff" / "update.py")
        update = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(update)
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "data"
            (root / "world").mkdir(parents=True)
            (root / "schema").mkdir()
            for label in ("../world", "..\\world", "world"):
                with self.subTest(label=label):
                    with self.assertRaises(ValueError):
                        update.export_path(root, label, root)
            self.assertEqual(update.export_path(root / "exports", "next", root), (root / "exports" / "next").resolve())

    def test_update_missing_game_clear_error(self):
        r = run_cli(TOOLS / "version-diff" / "update.py", "--game", "Z:/definitely/not/a/game")
        self.assertEqual(r.returncode, 2)
        self.assertIn("--self-test", r.stderr)

    def test_update_self_test(self):
        r = run_cli(TOOLS / "version-diff" / "update.py", "--self-test")
        # breaking synthetic changes -> exit 1, but the workflow itself must complete
        self.assertEqual(r.returncode, 1, r.stderr)
        self.assertIn("compatibility report", r.stdout)
        self.assertIn("Potentially broken", r.stdout)

    def test_audit_scan_report_check(self):
        with tempfile.TemporaryDirectory() as tmp:
            cov = Path(tmp) / "coverage.json"
            r = run_cli(TOOLS / "protocol-audit" / "audit.py", "scan",
                        "--data", str(FIXTURES / "old"), "--workspace", str(TOOLS.parent),
                        "--out", str(cov), "--verified", str(Path(tmp) / "none.json"))
            self.assertEqual(r.returncode, 0, r.stderr)
            doc = json.loads(cov.read_text(encoding="utf-8"))
            self.assertEqual(doc["game_version"], "1.2.3")
            md = Path(tmp) / "report.md"
            r = run_cli(TOOLS / "protocol-audit" / "audit.py", "report",
                        "--coverage", str(cov), "--markdown", str(md))
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertIn("Protocol coverage", md.read_text(encoding="utf-8"))
            r = run_cli(TOOLS / "protocol-audit" / "audit.py", "check", "--coverage", str(cov))
            self.assertEqual(r.returncode, 0, r.stderr)

    def test_audit_check_fails_on_dirty_bits(self):
        sys.path.insert(0, str(TOOLS / "protocol-audit" / "tests"))
        import synthetic as syn

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            data = root / "data"
            s = syn.make_schema()
            s["behaviours"][2]["sync_vars"][0]["dirty_bit"] = 64
            syn.write_export(data, schema=s)
            cov = root / "coverage.json"
            r = run_cli(TOOLS / "protocol-audit" / "audit.py", "scan", "--data", str(data),
                        "--workspace", str(TOOLS.parent), "--out", str(cov),
                        "--verified", str(root / "none.json"))
            self.assertEqual(r.returncode, 0, r.stderr)
            r = run_cli(TOOLS / "protocol-audit" / "audit.py", "check", "--coverage", str(cov))
            self.assertEqual(r.returncode, 1)
            self.assertIn("dirty-bit", r.stdout)


if __name__ == "__main__":
    unittest.main(verbosity=2)
