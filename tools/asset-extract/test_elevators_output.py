"""Regression coverage for the targeted extractor entry points."""

import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import extract  # noqa: E402


class FakeExtractor:
    def __init__(self, _data_dir):
        self.static_blockers = set()
        self.failures = {}

    def build_scenes(self):
        return [extract.FACILITY_SCENE]


class ElevatorOutputTest(unittest.TestCase):
    def test_targeted_runs_write_elevator_data(self):
        expected = {
            "default": {"object": "test", "door_panels": []},
            "custom": [{"group": 1, "chamber": {"object": "DiagonalCargoElevator_GateB",
                       "gate_b_animation": {"default": "Moving Loop", "states": []}}}],
        }
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "schema").mkdir()
            (root / "schema" / "schema.json").write_text("{}", encoding="utf-8")
            output = root / "world"
            with (
                patch.object(extract, "Extractor", FakeExtractor),
                patch.object(extract, "extract_elevators", return_value=expected),
                patch.object(extract, "extract_mapgen", return_value={}),
                patch.object(extract, "write_colliders"),
                patch.object(extract, "extract_identities", return_value={"scene": [], "prefabs": [], "nested": []}),
                patch.object(extract, "extract_roles", return_value=[]),
            ):
                for target in ("identities", "colliders"):
                    with self.subTest(target=target):
                        path = output / "elevators.json"
                        path.unlink(missing_ok=True)
                        with patch.object(sys, "argv", ["extract.py", str(root), str(output), target]):
                            self.assertEqual(extract.main(), 0)
                        self.assertEqual(json.loads(path.read_text(encoding="utf-8")), expected)


if __name__ == "__main__":
    unittest.main()
