"""Synthetic ONLY: none of these files are game data or attest a real PB2 boot."""
import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location("admit", Path(__file__).with_name("admit.py"))
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)


class SyntheticAdmission(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        root = Path(self.tmp.name)
        self.data, self.authority, self.dest = root / "ordinary", root / "authority", root / "staged"
        self.inventory = root / "synthetic-inventory.json"
        self.inventory_pin = self.jsonwrite(self.inventory, {"synthetic": True})
        self.pinset = {}
        for folder, (_, paths) in m.ORDINARY.items():
            rows = []
            for name in paths:
                p = self.data / folder / name
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_text(json.dumps({"synthetic": name}), encoding="utf-8")
                rows.append(dict(path=f"x:/synthetic/{folder}/{name}", **m.digest_file(p)))
            self.pinset[folder] = (self.jsonwrite(self.data / folder / "receipt.json", {"files": rows}), paths)
        fixtures = {m.SCHEMA: {"messages":[1], "behaviours":[1], "writers":{"test":"X"},
                               "generated_writers":{"test":[1]}}, m.IDS: {"scene":[1], "prefabs":[1], "nested":[1]}}
        self.auth = {"format":"slrusted-private-pb2-authority-v1", "complete_runtime_pair":True,
                     "approved_private_use":True, "source_reference":"SYNTHETIC TEST ONLY", "files":{},
                     "version":m.VERSION, "steam_build":m.BUILD, "source_inventory_sha256":self.inventory_pin}
        for name, value in fixtures.items():
            p = self.authority / name
            p.parent.mkdir(parents=True)
            self.jsonwrite(p, value)
            self.auth["files"][name] = m.digest_file(p)
        self.anchor = self.repin()

    def jsonwrite(self, p, obj):
        raw = json.dumps(obj).encode("utf-8")
        p.write_bytes(raw)
        return hashlib.sha256(raw).hexdigest()

    def repin(self):
        return self.jsonwrite(self.authority / "authority.json", self.auth)

    def verify(self, anchor):
        return m.admit(self.data, self.inventory, self.authority, self.dest, ordinary=self.pinset,
                       inventory_pin=self.inventory_pin, trusted=anchor)

    def test_unenrolled_bundle_cannot_admit_itself(self):
        self.assertEqual(self.verify(None)["unadmitted"], [m.SCHEMA, m.IDS])
        self.assertFalse(self.dest.exists())

    def test_enrolled_synthetic_transaction_and_no_overwrite(self):
        report = self.verify(self.anchor)
        self.assertEqual(report["status"], "STAGED")
        self.assertEqual(len(report["files"]), 7)
        for name, row in report["files"].items():
            self.assertEqual(row["sha256"], m.digest_file(self.dest/"data"/name)["sha256"])
        self.assertEqual(json.loads((self.dest/"provenance.json").read_bytes()), report)
        with self.assertRaises(ValueError):
            self.verify(self.anchor)

    def test_altered_authority_receipt(self):
        self.auth["steam_build"] = "0"
        self.repin()
        with self.assertRaisesRegex(ValueError, "SHA mismatch"):
            self.verify(self.anchor)

    def test_reviewed_wrong_build(self):
        self.auth["steam_build"] = "0"
        with self.assertRaisesRegex(ValueError, "unqualified"):
            self.verify(self.repin())

    def test_partial_or_empty_pair_rejected_even_when_pinned(self):
        for obj in ({"complete_runtime": False}, {"scene": [], "nested": [], "prefabs": []}):
            with self.subTest(obj=obj):
                f = self.authority/m.IDS
                self.jsonwrite(f, obj)
                self.auth["files"][m.IDS] = m.digest_file(f)
                with self.assertRaises(ValueError):
                    self.verify(self.repin())
                self.assertFalse(self.dest.exists())
                self.assertFalse(list(self.dest.parent.glob(".pb2-private-*")))

    def test_altered_payload_cleans_stage(self):
        (self.authority/m.IDS).write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "input SHA/size mismatch"):
            self.verify(self.anchor)
        self.assertFalse(self.dest.exists())
        self.assertFalse(list(self.dest.parent.glob(".pb2-private-*")))

    def test_ordinary_tamper_detected_even_without_authority(self):
        (self.data/"roles-only"/"world"/"roles.json").write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "input SHA/size mismatch"):
            self.verify(None)

    def test_changed_source_inventory_refused(self):
        self.inventory.write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "inventory SHA mismatch"):
            self.verify(self.anchor)
        self.assertFalse(self.dest.exists())

    def test_missing_ordinary_input(self):
        (self.data/"roles-only"/"world"/"roles.json").unlink()
        with self.assertRaises(OSError):
            self.verify(self.anchor)
        self.assertFalse(self.dest.exists())

    def test_missing_authority_input(self):
        (self.authority/m.SCHEMA).unlink()
        with self.assertRaises(OSError):
            self.verify(self.anchor)
        self.assertFalse(self.dest.exists())

    def test_malformed_receipt_fails_before_output(self):
        (self.data/"roles-only"/"receipt.json").write_bytes(b"{}")
        with self.assertRaisesRegex(ValueError, "receipt SHA mismatch"):
            self.verify(self.anchor)

    def test_no_replace_external_existing(self):
        stage = self.dest.with_name("something")
        stage.mkdir()
        self.dest.mkdir()
        with self.assertRaises(OSError):
            m.publish_new(stage, self.dest)
        self.assertTrue(stage.is_dir())
        self.assertTrue(self.dest.is_dir())


if __name__ == "__main__":
    unittest.main()
