"""Synthetic orchestration checks; no Unity assets or extractor subprocesses."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import subprocess

from batch_extract import (
    POLICY, Stage, compare_records, key_for, open_cache, output_hashes, read_json, validate, write_receipt,
    digest, run_stage,
)


class BatchTests(unittest.TestCase):
    def setUp(self):
        self.stage = Stage("example", "records.json", "rows", 2, ("name",), ("value",))
        self.rows = {"rows": [{"name": "a", "value": 1}, {"name": "b", "value": 2}]}

    def test_key_order_and_dependency_changes(self):
        first = {"source": {"a": "x", "b": "y"}, "scope": "one"}
        self.assertEqual(key_for(first), key_for({"scope": "one", "source": {"b": "y", "a": "x"}}))
        for changed in ({"source": {"a": "z", "b": "y"}, "scope": "one"},
                        {"source": {"a": "x", "b": "y"}, "scope": "two"},
                        {"source": {"a": "x"}, "scope": "one"}):
            self.assertNotEqual(key_for(first), key_for(changed))

    def test_scope_and_ambiguity(self):
        validate(self.stage, self.rows)
        with self.assertRaises(ValueError):
            validate(self.stage, {"rows": [self.rows["rows"][0]]})
        with self.assertRaises(ValueError):
            validate(self.stage, {"rows": [self.rows["rows"][0]] * 2})
        changes = compare_records(self.stage, self.rows, {"rows": [
            {"name": "a", "value": 3}, {"name": "c", "value": 1}, {"name": "c", "value": 2}
        ]})
        self.assertEqual(changes["changed"], [{"key": ("a",), "fields": ["value"]}])
        self.assertEqual(changes["removed"], [("b",)])
        self.assertEqual(changes["ambiguous"], [{"key": ("c",), "before": 0, "after": 2}])

    def test_cache_integrity_and_partial_rejection(self):
        with tempfile.TemporaryDirectory() as temporary:
            inputs = {"stage": "example", "output": self.stage.output, "approved_output_sha256": None}
            directory = Path(temporary) / key_for(inputs)
            directory.mkdir()
            output = directory / "output"
            output.mkdir()
            (output / self.stage.output).write_text(json.dumps(self.rows))
            for name in ("stdout.log", "stderr.log"):
                (directory / name).write_bytes(b"")
            receipt = {"stage": "example", "policy": POLICY, "status": "complete_scoped", "exit_code": 0,
                       "inputs": inputs, "key": key_for(inputs), "outputs": output_hashes(output, self.stage),
                       "logs": {name: digest(directory / name) for name in ("stdout.log", "stderr.log")}}
            write_receipt(directory / "receipt.json", receipt)
            self.assertEqual(open_cache(directory, self.stage)[1], self.rows)
            with self.assertRaises(FileExistsError):
                write_receipt(directory / "receipt.json", receipt)
            (output / "unexpected.json").write_text("{}")
            with self.assertRaises(ValueError):
                open_cache(directory, self.stage)
            (output / "unexpected.json").unlink()
            (output / self.stage.output).write_text(json.dumps({"rows": [{"name": "a", "value": 5}, {"name": "b", "value": 2}]}))
            with self.assertRaises(ValueError):
                open_cache(directory, self.stage)
            receipt["status"] = "failed"
            (directory / "receipt.json").write_text(json.dumps(receipt))
            with self.assertRaises(ValueError):
                open_cache(directory, self.stage)

    def test_exact_approved_bytes_required(self):
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary)
            path = output / self.stage.output
            path.write_text(json.dumps(self.rows))
            stage = Stage("example", self.stage.output, "rows", 2, ("name",), ("value",), digest(path))
            output_hashes(output, stage)
            path.write_text(json.dumps({"rows": [{"name": "a", "value": {}}, {"name": "b", "value": 2}]}))
            with self.assertRaises(ValueError):
                output_hashes(output, stage)

    def test_launch_failure_and_timeout_receipts(self):
        with tempfile.TemporaryDirectory() as temporary:
            cache = Path(temporary)
            invocation = cache / "invocation"
            invocation.mkdir()
            for error in (OSError("could not launch"), subprocess.TimeoutExpired("synthetic", 180)):
                with patch("batch_extract.resource_check"), patch("batch_extract.subprocess.run", side_effect=error):
                    inputs = {"stage": self.stage.mode, "output": self.stage.output,
                              "approved_output_sha256": None}
                    result = run_stage(self.stage, inputs, cache, None, cache, invocation, 1)
                self.assertEqual(result["status"], "failed")
                receipt = read_json(Path(result["path"]) / "receipt.json")
                self.assertEqual(receipt["status"], "failed")
                self.assertIsNone(receipt["exit_code"])
                self.assertFalse((cache / self.stage.mode / key_for(inputs)).exists())

    def test_duplicate_keys_and_invalid_numbers(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "data.json"
            for value in ('{"a":1,"a":2}', '{"a":NaN}'):
                path.write_text(value)
                with self.assertRaises(ValueError):
                    read_json(path)


if __name__ == "__main__":
    unittest.main()
