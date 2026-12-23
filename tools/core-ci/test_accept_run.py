"""Negative controls for accepting a scheduled delta from unfiltered and exact raw logs."""
import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location("accept_run", Path(__file__).with_name("accept_run.py"))
verifier = importlib.util.module_from_spec(spec)
spec.loader.exec_module(verifier)


class AcceptanceTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.plan = {"production_sha": "1" * 40, "catalog_git": "2" * 40,
                     "targets": {"Linux": {"sample": {"new": ["new"], "previously_passed": ["old"],
                     "catalog_core_count": 2, "artifact": {"sha256": "3" * 64}}}}}
        self.p = self.root / "plan.json"
        self.p.write_text(json.dumps(self.plan))
        self.h = hashlib.sha256(self.p.read_bytes()).hexdigest()
        self.receipt = {"status": "SCOPED_PASS", "platform": "Linux", "production_sha": self.plan["production_sha"],
                        "catalog_git": self.plan["catalog_git"], "admission_sha256": self.h,
                        "tests": {"sample": {"selected": 1, "passed": ["new"], "sha256": "3" * 64}}}
        self.r = self.root / "receipt.json"
        self.r.write_text(json.dumps(self.receipt))
        self.write_log("list", "new: test\nold: test\n\n2 tests, 0 benchmarks\n")
        self.write_log("ignored", "\n0 tests, 0 benchmarks\n")
        self.write_log("batch-0", "test new ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured;\n")

    def write_log(self, name, stdout):
        for suffix, value in (("stdout", stdout), ("stderr", ""), ("rc", "0")):
            (self.root / ("sample-" + name + "." + suffix)).write_text(value, encoding="utf-8")

    def verify(self):
        return verifier.accept(self.p, self.h, self.root, "Linux")

    def test_only_exact_new_name_is_accepted(self):
        self.assertEqual(self.verify()["newly_passed"], 1)
        self.write_log("batch-0", "test old ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured;\n")
        with self.assertRaises(ValueError):
            self.verify()

    def test_absence_or_interruption_is_not_success(self):
        self.r.unlink()
        self.assertEqual(self.verify()["status"], "NOT RUN")
        self.r.write_text('{"status": "RUNNING"}')
        self.assertEqual(self.verify()["status"], "HOLD")

    def test_ignored_is_not_substitutable(self):
        self.write_log("ignored", "new: test\n\n1 test, 0 benchmarks\n")
        with self.assertRaises(ValueError):
            self.verify()

    def test_matching_receipt_does_not_override_exit_or_extra_batch(self):
        rc = self.root / "sample-batch-0.rc"
        rc.write_text("1")
        with self.assertRaises(ValueError):
            self.verify()
        rc.write_text("0")
        (self.root / "sample-batch-7.stdout").write_text("extra attempt")
        with self.assertRaises(ValueError):
            self.verify()

    def test_nomination_must_be_the_approved_bytes(self):
        self.p.write_text(self.p.read_text() + "\n")
        with self.assertRaisesRegex(ValueError, "SHA-256 mismatch"):
            self.verify()


if __name__ == "__main__":
    unittest.main()
