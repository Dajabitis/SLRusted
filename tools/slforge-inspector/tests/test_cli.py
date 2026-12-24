"""Tests for the inspector CLI contract and exit codes."""

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

TOOL_DIR = Path(__file__).resolve().parent.parent
if str(TOOL_DIR) not in sys.path:
    sys.path.insert(0, str(TOOL_DIR))

from slforge_inspector.cli import main  # noqa: E402

FIXTURES = TOOL_DIR / "fixtures"
SESSION = FIXTURES / "synthetic-session.ndjson"


def _run(argv):
    stdout = io.StringIO()
    stderr = io.StringIO()
    with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
        code = main(argv)
    return code, stdout.getvalue(), stderr.getvalue()


class CliTests(unittest.TestCase):
    def test_json_goes_to_stdout_by_default(self):
        code, stdout, stderr = _run(["--input", str(SESSION)])
        self.assertEqual(code, 0)
        self.assertEqual(stderr, "")
        report = json.loads(stdout)
        self.assertEqual(report["summary"]["records"], 52)
        self.assertTrue(stdout.endswith("\n"))

    def test_fixture_dir_loads_all_fixtures(self):
        code, stdout, stderr = _run(["--fixture-dir", str(FIXTURES)])
        self.assertEqual(code, 0)
        self.assertEqual(stderr, "")
        report = json.loads(stdout)
        self.assertEqual(report["summary"]["records"], 64)

    def test_json_and_markdown_files(self):
        with tempfile.TemporaryDirectory() as directory:
            json_path = Path(directory) / "report.json"
            markdown_path = Path(directory) / "report.md"
            code, stdout, stderr = _run(
                [
                    "--input",
                    str(SESSION),
                    "--json",
                    str(json_path),
                    "--markdown",
                    str(markdown_path),
                    "--title",
                    "Custom Title",
                ]
            )
            self.assertEqual(code, 0)
            self.assertEqual(stdout, "")
            self.assertEqual(stderr, "")
            report = json.loads(json_path.read_text(encoding="utf-8"))
            self.assertEqual(report["title"], "Custom Title")
            markdown = markdown_path.read_text(encoding="utf-8")
            self.assertTrue(markdown.startswith("# Custom Title\n"))
            self.assertIn("Offline inspection of supplied synthetic/NDJSON data only.", markdown)
            self.assertNotIn(str(FIXTURES), markdown)
            self.assertNotIn(str(FIXTURES), json_path.read_text(encoding="utf-8"))

    def test_json_dash_writes_to_stdout(self):
        code, stdout, stderr = _run(["--input", str(SESSION), "--json", "-"])
        self.assertEqual(code, 0)
        self.assertEqual(stderr, "")
        self.assertEqual(json.loads(stdout)["summary"]["records"], 52)

    def test_no_input_is_a_usage_error(self):
        stdout = io.StringIO()
        stderr = io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            with self.assertRaises(SystemExit) as context:
                main([])
        self.assertEqual(context.exception.code, 2)
        self.assertIn("at least one --input", stderr.getvalue())
        self.assertEqual(stdout.getvalue(), "")

    def test_missing_input_file_returns_2(self):
        code, stdout, stderr = _run(["--input", str(FIXTURES / "nope.ndjson")])
        self.assertEqual(code, 2)
        self.assertEqual(stdout, "")
        self.assertIn("cannot read input", stderr)

    def test_missing_fixture_dir_returns_2(self):
        code, _, stderr = _run(["--fixture-dir", str(FIXTURES / "nope")])
        self.assertEqual(code, 2)
        self.assertIn("fixture directory does not exist", stderr)

    def test_strict_mode_fails_on_problems(self):
        with tempfile.TemporaryDirectory() as directory:
            bad = Path(directory) / "bad.ndjson"
            bad.write_text(
                '{"schemaVersion":1,"record":"future.metric"}\n'
                '{"schemaVersion":1,"record":"plugin.registered","pluginId":"p"}\n',
                encoding="utf-8",
            )
            out = Path(directory) / "report.json"
            code, stdout, stderr = _run(["--input", str(bad), "--strict", "--json", str(out)])
            self.assertEqual(code, 3)
            self.assertEqual(stdout, "")
            self.assertIn("strict mode", stderr)
            self.assertFalse(out.exists())

    def test_tolerant_mode_lists_problems_and_succeeds(self):
        with tempfile.TemporaryDirectory() as directory:
            bad = Path(directory) / "bad.ndjson"
            bad.write_text(
                '{"schemaVersion":1,"record":"future.metric"}\n'
                '{"schemaVersion":1,"record":"plugin.registered","pluginId":"p"}\n',
                encoding="utf-8",
            )
            code, stdout, stderr = _run(["--input", str(bad)])
            self.assertEqual(code, 0)
            report = json.loads(stdout)
            self.assertEqual(report["summary"]["problems"], 1)
            self.assertEqual(report["summary"]["unknownRecords"], 1)
            self.assertEqual(report["summary"]["records"], 1)
            self.assertIn("1 input problem(s)", stderr)

    def test_version_flag(self):
        stdout = io.StringIO()
        stderr = io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            with self.assertRaises(SystemExit) as context:
                main(["--version"])
        self.assertEqual(context.exception.code, 0)
        self.assertIn("slforge-inspector 1.0.0", stdout.getvalue())


if __name__ == "__main__":
    unittest.main()
