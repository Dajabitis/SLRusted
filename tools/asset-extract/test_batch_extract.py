"""Synthetic orchestration checks; no Unity assets or extractor subprocesses."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import subprocess

from batch_extract import (
    POLICY, Stage, compare_records, key_for, open_cache, output_hashes, read_json, validate, write_receipt,
    digest, run_stage, verify_metadata, VERSION, BUILD, INVENTORY_PIN,
)


class BatchTests(unittest.TestCase):
    def setUp(self):
        self.stage = Stage("example", "records.json", "rows", 2, ("name",), ("value",))
        self.rows = {"rows": [{"name": "a", "value": 1}, {"name": "b", "value": 2}]}

    def test_roles_metadata_uses_exact_qualified_input_digest(self):
        value = {"game_version": VERSION, "steam_build_id": BUILD, "complete_runtime": False,
                 "source_inventory_sha256": INVENTORY_PIN.upper(), "unavailable": [],
                 "enums": [{"name": "PlayerRoles.RoleTypeId", "values": list(range(33))}]}
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "ordinary-gameplay-metadata.json"
            first = json.dumps(value)
            second = first + "\n"
            pins = {hashlib.sha256(text.encode()).hexdigest() for text in (first, second)}
            with patch("batch_extract.QUALIFIED_METADATA_SHA256", pins):
                for text in (first, second):
                    path.write_bytes(text.encode())
                    self.assertEqual(verify_metadata(path), digest(path))
                path.write_bytes((second + "\n").encode())
                with self.assertRaisesRegex(ValueError, "not qualified"):
                    verify_metadata(path)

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
            inputs = {"stage": "example", "output": self.stage.output, "approved_output_sha256": None, "qualification": "raw-v1"}
            directory = Path(temporary) / key_for(inputs)
            directory.mkdir()
            output = directory / "output"
            output.mkdir()
            (output / self.stage.output).write_text(json.dumps(self.rows))
            for name in ("stdout.log", "stderr.log"):
                (directory / name).write_bytes(b"")
            receipt = {"stage": "example", "policy": POLICY, "status": "complete_scoped", "exit_code": 0,
                       "inputs": inputs, "key": key_for(inputs), "outputs": output_hashes(output, self.stage)[0],
                       "qualified_outputs": output_hashes(output, self.stage)[1],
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

    def test_locker_format_only_qualification_and_cache_pins(self):
        value = {"prefabs": [{"object": "Rack", "chambers": []}], "conflicts": []}
        approved = (json.dumps(value, indent=2) + "\n").replace("\n", "\r\n").encode()
        pin = hashlib.sha256(approved).hexdigest()
        stage = Stage("lockers", "locker_anim.json", "prefabs", 1, ("object",), ("chambers",), pin)
        inputs = {"stage": stage.mode, "output": stage.output, "approved_output_sha256": pin,
                  "qualification": "locker-json-indent2-crlf-v1"}
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary) / key_for(inputs)
            directory.mkdir()
            root = directory / "output"
            root.mkdir()
            path = root / stage.output
            raw_bytes = json.dumps(value, indent=1).encode()
            path.write_bytes(raw_bytes)
            raw, qualified, serialized = output_hashes(root, stage)
            self.assertEqual(serialized, approved)
            self.assertEqual(qualified[stage.output], pin)
            self.assertNotEqual(raw[stage.output], pin)
            self.assertEqual(path.read_bytes(), raw_bytes)
            admitted = directory / "qualified" / stage.output
            admitted.parent.mkdir()
            admitted.write_bytes(serialized)
            for name in ("stdout.log", "stderr.log"):
                (directory / name).write_bytes(b"")
            receipt = {"stage": stage.mode, "policy": POLICY, "status": "complete_scoped", "exit_code": 0,
                       "inputs": inputs, "key": key_for(inputs), "outputs": raw, "qualified_outputs": qualified,
                       "logs": {name: digest(directory / name) for name in ("stdout.log", "stderr.log")}}
            write_receipt(directory / "receipt.json", receipt)
            self.assertEqual(open_cache(directory, stage)[1], value)
            admitted.write_bytes(approved + b" ")
            with self.assertRaises(ValueError):
                open_cache(directory, stage)
            admitted.write_bytes(approved)
            path.write_bytes(raw_bytes + b" ")
            with self.assertRaises(ValueError):
                open_cache(directory, stage)
            path.write_text('{"prefabs":[{"object":"Rack","chambers":[{}]}],"conflicts":[]}')
            with self.assertRaises(ValueError):
                output_hashes(root, stage)
            path.write_text('{"prefabs":[{"object":"Rack","object":"Rack","chambers":[]}],"conflicts":[]}')
            with self.assertRaises(ValueError):
                output_hashes(root, stage)

    def test_launch_failure_and_timeout_receipts(self):
        with tempfile.TemporaryDirectory() as temporary:
            cache = Path(temporary)
            invocation = cache / "invocation"
            invocation.mkdir()
            for error in (OSError("could not launch"), subprocess.TimeoutExpired("synthetic", 180)):
                with patch("batch_extract.resource_check"), patch("batch_extract.subprocess.run", side_effect=error):
                    inputs = {"stage": self.stage.mode, "output": self.stage.output,
                              "approved_output_sha256": None, "qualification": "raw-v1"}
                    result = run_stage(self.stage, inputs, cache, None, cache, invocation, 1)
                self.assertEqual(result["status"], "failed")
                receipt = read_json(Path(result["path"]) / "receipt.json")
                self.assertEqual(receipt["status"], "failed")
                self.assertIsNone(receipt["exit_code"])
                self.assertFalse((cache / self.stage.mode / key_for(inputs)).exists())

    def test_geometry_adoption_checks_exact_receipt_members_and_bytes(self):
        from batch_extract import GEOMETRY_FILES, verify_geometry
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            rows = []
            for name in GEOMETRY_FILES:
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(name.encode())
                rows.append({"path": "D:/old/" + name, "size": path.stat().st_size,
                             "sha256": digest(path)})
            receipt = {"scope": "geometry-only; not shipping dataset", "exitcode": 0,
                       "extractorGit": "test", "extractorSha256": "test",
                       "schemaSha256": digest(root / "schema/schema.json"), "files": rows}
            receipt_path = root / "receipt.json"
            receipt_path.write_text(json.dumps(receipt), encoding="utf-8")
            with patch("batch_extract.GEOMETRY_RECEIPT_PIN", digest(receipt_path)):
                first = verify_geometry(root)
                self.assertEqual(first, verify_geometry(root))
                extra = root / "unexpected.json"
                extra.write_bytes(b"{}")
                with self.assertRaises(ValueError):
                    verify_geometry(root)
                extra.unlink()
                member = root / "world/mapgen.json"
                member.write_bytes(b"changed")
                with self.assertRaises(ValueError):
                    verify_geometry(root)
                member.write_bytes(b"world/mapgen.json")
                receipt_path.write_text("{}", encoding="utf-8")
                with self.assertRaises(ValueError):
                    verify_geometry(root)
            receipt_path.write_text(json.dumps({**receipt, "exitcode": 1}), encoding="utf-8")
            with patch("batch_extract.GEOMETRY_RECEIPT_PIN", digest(receipt_path)):
                with self.assertRaises(ValueError):
                    verify_geometry(root)
            receipt_path.write_text(json.dumps({**receipt, "files": rows[:-1]}), encoding="utf-8")
            with patch("batch_extract.GEOMETRY_RECEIPT_PIN", digest(receipt_path)):
                with self.assertRaises(ValueError):
                    verify_geometry(root)

    def test_duplicate_keys_and_invalid_numbers(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "data.json"
            for value in ('{"a":1,"a":2}', '{"a":NaN}'):
                path.write_text(value)
                with self.assertRaises(ValueError):
                    read_json(path)


if __name__ == "__main__":
    unittest.main()
