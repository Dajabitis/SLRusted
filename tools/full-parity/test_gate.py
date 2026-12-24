"""Gate-control tests only. No game, real fixture, authorization or release attestations."""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("full_gate", Path(__file__).with_name("gate.py"))
gate = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gate)


class GateTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.src, self.ev = self.root / "source", self.root / "evidence"
        self.src.mkdir()
        self.ev.mkdir()
        self.admit = self.src / "tools/private-data-admission/admit.py"
        self.coverage = self.src / "tools/ci-test-coverage.py"
        self.admit.parent.mkdir(parents=True)
        self.data = {"status": "INPUTS_VERIFIED", "unadmitted": [], "version": "unit-test-version",
                     "steam_build": gate.BUILD, "source_inventory_sha256": "synthetic-control",
                     "files": {str(n): {"unit": n} for n in range(7)}}
        self.admit.write_text("import json;print(json.dumps(" + repr(self.data) + "))")
        self.coverage.write_text("import json\ndef read_json(p): return json.loads(p.read_bytes())\n"
                                 "def read_bound_json(p): return read_json(p), 'fixture'\n"
                                 "def compound_key(r): return [r['name']]\n"
                                 "def validate(w,l,m,h): return {'classification_coverage':'COMPLETE_FOR_SUPPLIED_SCOPE','errors':{}}\n")
        cat = self.src / "tools/core-ci/catalog.json"
        cat.parent.mkdir()
        cat.write_text('{"targets":[]}')
        self.git("init", "--quiet")
        self.git("add", "tools")
        self.git("-c", "user.name=Unit Test", "-c", "user.email=unit@example.invalid", "commit", "-qm", "test fixture")
        self.sha = self.git("rev-parse", "HEAD")
        self.args = argparse.Namespace(checkout=self.src, inventory=self.root / "input", ordinary_root=self.root,
                                       authority_root=None, evidence=self.ev)
        self.fingerprint = gate.identity({k: self.data[k] for k in ("version", "steam_build", "source_inventory_sha256", "files")})
        self.header = {"candidate": self.sha, "steam_build": gate.BUILD, "data_identity": self.fingerprint}
        self.bundle = dict(self.header, files={}, scope=gate.SCOPE, no_central=True, no_listing=True,
                           server_executables={"windows": "test-windows.bin", "linux": "test-linux.bin"})
        win = bytearray(128); win[:2] = b"MZ"; win[60:64] = (64).to_bytes(4, "little")
        win[64:70] = b"PE\0\0\x64\x86"; win[88:90] = b"\x0b\x02"
        lin = bytearray(64); lin[:6] = b"\x7fELF\x02\x01"; lin[18:20] = b"\x3e\x00"
        self.put("test-windows.bin", bytes(win))
        self.put("test-linux.bin", bytes(lin))
        self.row = {"package": "example", "target_kind": ["lib"], "target": "example", "name": "sample"}
        self.put("coverage-manifest.json", {"scope": gate.SCOPE, "commit": self.sha, "rows": [self.row]})
        for os_name in ("windows", "linux"):
            self.put(os_name + "-inventory.json", {"rows": [self.row]})
        for stage in gate.STEPS[2:]:
            os_name = stage.split("_")[0]
            primary = stage + ".log"
            self.put(primary, ("unit-test-capture:" + stage).encode())
            receipt = dict(self.header, platform=os_name, stage=stage, primary_capture=primary, raw_evidence=[primary],
                           server_executable_sha256=self.bundle["files"]["test-" + os_name + ".bin"], status="PASS")
            if stage.endswith("_strict"):
                line = b"test strict_release_workspace_fixtures ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured;\n"
                self.put(stage + ".stdout", line)
                self.put(stage + ".stderr", b"")
                self.put(stage + ".rc", b"0")
                receipt.update(rc=stage + ".rc", environment={"SLRUSTED_STRICT_FIXTURES": "1"}, exit=0,
                               stdout=stage + ".stdout", stderr=stage + ".stderr")
            elif stage.endswith("_native"):
                case_ids = [gate.identity(["sample"])]
                self.put(stage + ".stdout", b"test sample ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured;\n")
                self.put(stage + ".stderr", b"")
                self.put(stage + ".rc", b"0")
                batches = [{"case_ids": case_ids, "stdout": stage + ".stdout", "stderr": stage + ".stderr",
                            "rc": stage + ".rc"}]
                receipt.update(passed_case_ids=case_ids, failed=0, skipped=0, strict_fixtures=True,
                               scope_conflicts=[], policy_exclusions={}, batches=batches)
            else:
                receipt.update(loopback_only=True, original_unmodified_client=True, client_version=self.data["version"],
                               scenarios=dict.fromkeys(gate.CLIENT | gate.LIFECYCLE, "PASS"))
            self.put(stage + ".json", receipt)

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.src, text=True).strip()

    def put(self, name, data):
        data = data if isinstance(data, bytes) else json.dumps(data).encode()
        (self.ev / name).write_bytes(data)
        self.bundle["files"][name] = hashlib.sha256(data).hexdigest()

    def result(self, approved=True):
        p = self.ev / "result-manifest.json"
        p.write_text(json.dumps(self.bundle))
        with patch.object(gate, "REVIEWED_RESULT_MANIFESTS", {gate.digest(p)} if approved else set()):
            return gate.evaluate(self.args)

    def change(self, stage, **kw):
        file = stage + ".json"
        data = json.loads((self.ev / file).read_bytes())
        self.put(file, dict(data, **kw))

    def test_synthetic_complete_graph_and_unreviewed_bundle(self):
        self.assertEqual(self.result()["full_parity"], "PASS")
        self.assertEqual(self.result(False)["full_parity"], "BLOCKED")

    def test_structured_evidence_and_native_header_consumed_once(self):
        manifest = self.ev / "result-manifest.json"
        manifest.write_text(json.dumps(self.bundle))
        pin = gate.digest(manifest)
        observed = {manifest: 0, self.ev / "linux_native.json": 0,
                    self.ev / "test-linux.bin": 0, self.ev / "linux-inventory.json": 0}
        original_open = Path.open

        def counted_open(path, *args, **kwargs):
            if path in observed:
                observed[path] += 1
            return original_open(path, *args, **kwargs)

        with patch.object(Path, "open", counted_open), patch.object(gate, "REVIEWED_RESULT_MANIFESTS", {pin}):
            self.assertEqual(gate.evaluate(self.args)["full_parity"], "PASS")
        self.assertEqual(set(observed.values()), {1}, observed)

    def test_nonzero_strict_process_rc_is_not_a_pass(self):
        self.put("windows_strict.rc", b"1")
        self.assertEqual(self.result()["stages"]["windows_strict"], "FAIL")

    def test_other_revision_or_platform_cannot_satisfy_linux(self):
        self.change("linux_native", candidate="0" * 40)
        self.assertEqual(self.result()["full_parity"], "FAIL")
        self.change("linux_native", candidate=self.sha, platform="windows")
        self.assertEqual(self.result()["full_parity"], "FAIL")

    def test_renamed_windows_artifact_not_linux(self):
        self.bundle["server_executables"]["linux"] = "test-windows.bin"
        self.assertEqual(self.result()["full_parity"], "FAIL")

    def test_duplicate_witness_or_missing_client_cannot_satisfy_two_stages(self):
        self.change("linux_original_client", primary_capture="windows_original_client.log",
                    raw_evidence=["windows_original_client.log"])
        self.assertEqual(self.result()["full_parity"], "FAIL")
        self.change("linux_original_client", primary_capture="linux_original_client.log",
                    raw_evidence=["linux_original_client.log"], original_unmodified_client=False)
        self.assertEqual(self.result()["full_parity"], "FAIL")

    def test_strict_disabled_or_coverage_only_cannot_pass(self):
        self.change("windows_strict", environment={"SLRUSTED_STRICT_FIXTURES": "0"})
        self.assertEqual(self.result()["full_parity"], "FAIL")
        self.change("windows_strict", environment={"SLRUSTED_STRICT_FIXTURES": "1"})
        self.change("windows_native", passed_case_ids=[])
        self.assertEqual(self.result()["full_parity"], "FAIL")

    def test_claimed_pass_without_matching_native_stdout_fails(self):
        self.put("windows_native.stdout", b"test other ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured;\n")
        self.assertEqual(self.result()["stages"]["windows_native"], "FAIL")

    def test_modified_admission_tool_is_not_executed(self):
        self.admit.write_text("raise SystemExit(17)")
        self.assertIn("differs from committed", self.result()["reason"])

    def test_old_build_cannot_qualify_even_with_other_receipts(self):
        self.data["steam_build"] = "historical-test-build"
        self.admit.write_text("import json;print(json.dumps(" + repr(self.data) + "))")
        self.git("add", "tools")
        self.git("-c", "user.name=Unit Test", "-c", "user.email=unit@example.invalid", "commit", "-qm", "other fixture")
        self.assertEqual(self.result()["stages"]["private_data"], "FAIL")


if __name__ == "__main__":
    unittest.main()
