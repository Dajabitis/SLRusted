"""Determinism tests: same input must produce byte-identical reports."""

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

TOOL_DIR = Path(__file__).resolve().parent.parent
if str(TOOL_DIR) not in sys.path:
    sys.path.insert(0, str(TOOL_DIR))

from slforge_inspector.aggregate import build_report  # noqa: E402
from slforge_inspector.json_report import render_json  # noqa: E402
from slforge_inspector.loader import load_inputs  # noqa: E402
from slforge_inspector.markdown import render_markdown  # noqa: E402
from slforge_inspector.validate import collect_records  # noqa: E402

FIXTURES = TOOL_DIR / "fixtures"
LAUNCHER = TOOL_DIR / "inspector.py"


def _report(fixture_names):
    documents, problems, _ = load_inputs([FIXTURES / name for name in fixture_names], [])
    return build_report(collect_records(documents, problems))


class RenderDeterminismTests(unittest.TestCase):
    def test_repeated_builds_are_identical(self):
        names = [
            "synthetic-session.ndjson",
            "synthetic-reload.ndjson",
            "synthetic-sparse.ndjson",
        ]
        first = _report(names)
        second = _report(names)
        self.assertEqual(first, second)
        self.assertEqual(render_json(first), render_json(second))
        self.assertEqual(render_markdown(first), render_markdown(second))

    def test_report_has_no_wall_clock_or_paths(self):
        report = _report(["synthetic-session.ndjson"])
        text = render_json(report)
        self.assertNotIn("timestamp", text.lower())
        self.assertNotIn(str(FIXTURES), text)
        self.assertNotIn("SLRusted", text)
        self.assertNotIn("\\", render_markdown(report))

    def test_json_is_standard_json(self):
        import json

        report = _report(["synthetic-session.ndjson"])
        parsed = json.loads(render_json(report))
        self.assertEqual(parsed, report)


class LauncherProcessTests(unittest.TestCase):
    """Exercise the authoritative launcher twice in separate processes."""

    def _run_launcher(self, json_path, markdown_path, cwd):
        return subprocess.run(
            [
                sys.executable,
                "-I",
                str(LAUNCHER),
                "--fixture-dir",
                str(FIXTURES),
                "--json",
                str(json_path),
                "--markdown",
                str(markdown_path),
            ],
            cwd=str(cwd),
            capture_output=True,
            text=True,
            check=False,
        )

    def test_two_processes_produce_identical_bytes(self):
        with tempfile.TemporaryDirectory() as directory:
            directory_path = Path(directory)
            json_one, json_two = directory_path / "one.json", directory_path / "two.json"
            md_one, md_two = directory_path / "one.md", directory_path / "two.md"
            first = self._run_launcher(json_one, md_one, cwd=directory_path)
            second = self._run_launcher(json_two, md_two, cwd=TOOL_DIR)
            self.assertEqual(first.returncode, 0, first.stderr)
            self.assertEqual(second.returncode, 0, second.stderr)
            self.assertEqual(first.stderr, "")
            self.assertEqual(json_one.read_bytes(), json_two.read_bytes())
            self.assertEqual(md_one.read_bytes(), md_two.read_bytes())
            self.assertIn(b"SLForge Inspector Report", json_one.read_bytes())


if __name__ == "__main__":
    unittest.main()
