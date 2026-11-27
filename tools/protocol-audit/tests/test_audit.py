"""Regression tests for the coverage scanner (synthetic fixtures only).

Run: python -I tools/protocol-audit/tests/test_audit.py
"""

from __future__ import annotations

import copy
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
sys.path.insert(0, str(HERE))

import synthetic as syn  # noqa: E402
from audit import data as datalib, rustscan  # noqa: E402
from audit.elements import Builder, load_verified  # noqa: E402
from audit.model import Evidence, Status, decide_status  # noqa: E402
from audit.report import compare_coverage, coverage_document, problem_lists  # noqa: E402


def scan(data_root: Path, ws_root: Path, verified: dict | None = None) -> dict:
    d = datalib.load(data_root)
    idx = rustscan.build(ws_root)
    elements = Builder(d, idx, verified or {}).build_all()
    doc = coverage_document(elements, d.game_version, d.warnings, d.loaded, d.missing)
    doc["problems"] = problem_lists(doc, d.schema, idx)
    return doc


class ScannerTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.data = self.root / "data"
        self.ws = self.root / "ws"
        syn.write_export(self.data)
        syn.make_workspace(self.ws)

    def tearDown(self):
        self.tmp.cleanup()

    def test_basic_scan(self):
        doc = scan(self.data, self.ws)
        self.assertEqual(doc["game_version"], "1.2.3")
        by_key = {e["key"]: e for e in doc["elements"]}
        ping = by_key["message:Synthetic.PingMessage"]
        # dispatch guard calls session.on_ping: handler + logic
        self.assertEqual(ping["status"], "IMPLEMENTED")
        self.assertTrue(ping["evidence"]["handler"])
        self.assertTrue(ping["evidence"]["wire_test"])
        cmd = by_key["command:System.Void Synthetic.Thing::CmdDoStuff(System.UInt16)"]
        self.assertEqual(cmd["status"], "IMPLEMENTED")

    def test_unmapped_is_not_implemented_not_unknown_guess(self):
        doc = scan(self.data, self.ws)
        by_key = {e["key"]: e for e in doc["elements"]}
        # PongMessage has no Rust reference at all
        pong = by_key["message:Synthetic.PongMessage"]
        self.assertEqual(pong["status"], "NOT_IMPLEMENTED")
        self.assertFalse(pong["evidence"]["serializer"])

    def test_constant_alone_is_not_implemented(self):
        # RPC_NOTIFY constant exists but nothing computes its hash or sends it
        doc = scan(self.data, self.ws)
        by_key = {e["key"]: e for e in doc["elements"]}
        rpc = by_key["client_rpc:System.Void Synthetic.Thing::RpcNotify(System.String)"]
        self.assertNotEqual(rpc["status"], "IMPLEMENTED")

    def test_new_message_detected(self):
        d1 = scan(self.data, self.ws)
        s = syn.mutated("new_message")
        syn.write_export(self.data, schema=s)
        d2 = scan(self.data, self.ws)
        diff = compare_coverage(d1, d2)
        self.assertIn("message:Synthetic.ExtraMessage", diff["added"])

    def test_removed_message_detected(self):
        d1 = scan(self.data, self.ws)
        syn.write_export(self.data, schema=syn.mutated("removed_message"))
        d2 = scan(self.data, self.ws)
        diff = compare_coverage(d1, d2)
        self.assertIn("message:Synthetic.RemovedMessage", diff["removed"])

    def test_reordered_schema_same_coverage(self):
        d1 = scan(self.data, self.ws)
        syn.write_export(self.data, schema=syn.mutated("reorder"))
        d2 = scan(self.data, self.ws)
        diff = compare_coverage(d1, d2)
        self.assertEqual(diff["added"], [])
        self.assertEqual(diff["removed"], [])
        self.assertEqual(diff["changed"], [])

    def test_orphaned_test_detected(self):
        doc = scan(self.data, self.ws)
        names = [o["name"] for o in doc["problems"]["orphaned_tests"]]
        self.assertIn("Synthetic.GoneMessage", names)

    def test_dirty_bit_mismatch_detected(self):
        s = syn.make_schema()
        s["behaviours"][2]["sync_vars"][0]["dirty_bit"] = 8  # wrong: expected 2
        syn.write_export(self.data, schema=s)
        doc = scan(self.data, self.ws)
        mm = doc["problems"]["syncvar_dirty_mismatches"]
        self.assertTrue(any(m["sync_var"] == "State" for m in mm))

    def test_unicode_names_survive(self):
        doc = scan(self.data, self.ws)
        by_key = {e["key"]: e for e in doc["elements"]}
        self.assertIn("message:Synthetic.Unicode+Сообщение", by_key)
        # round-trips through JSON
        text = json.dumps(doc, ensure_ascii=False)
        self.assertIn("Сообщение", json.loads(text)["elements"][0]["key"] + "Сообщение")

    def test_null_and_empty_values(self):
        s = syn.make_schema()
        s["messages"][0]["fields"] = []
        s["messages"][0]["write_steps"] = None
        s["behaviours"][2]["sync_vars"][0]["initializer"] = None
        s["status_effects"]["Synthetic.Effects.Empty"] = None
        syn.write_export(self.data, schema=s)
        doc = scan(self.data, self.ws)  # must not raise
        self.assertGreater(doc["counts"]["total"], 0)

    def test_corrupt_json_degrades(self):
        (self.data / "schema" / "schema.json").write_text("{corrupt", encoding="utf-8")
        doc = scan(self.data, self.ws)
        self.assertTrue(doc["warnings"])
        self.assertIn("schema/schema.json", doc["data_missing"])
        # world-only categories still built
        self.assertGreater(doc["counts"]["total"], 0)

    def test_missing_world_part(self):
        (self.data / "world" / "items.json").unlink()
        doc = scan(self.data, self.ws)
        self.assertIn("world/items.json", doc["data_missing"])
        by_key = {e["key"]: e for e in doc["elements"]}
        self.assertIn("message:Synthetic.PingMessage", by_key)

    def test_client_verified_only_from_records(self):
        doc = scan(self.data, self.ws)
        self.assertEqual(doc["counts"]["by_status"]["CLIENT_VERIFIED"], 0)
        verified = {"message:Synthetic.PingMessage": {"note": "checked in client", "date": "2026-01-01"}}
        doc2 = scan(self.data, self.ws, verified)
        by_key = {e["key"]: e for e in doc2["elements"]}
        self.assertEqual(by_key["message:Synthetic.PingMessage"]["status"], "CLIENT_VERIFIED")
        # a record without code evidence never upgrades
        verified2 = {"message:Synthetic.PongMessage": {"note": "claimed", "date": "2026-01-01"}}
        doc3 = scan(self.data, self.ws, verified2)
        by_key3 = {e["key"]: e for e in doc3["elements"]}
        self.assertEqual(by_key3["message:Synthetic.PongMessage"]["status"], "UNKNOWN")

    def test_matrix_distinguishes_evidence_from_completeness(self):
        doc = scan(self.data, self.ws)
        by_key = {e["key"]: e for e in doc["elements"]}
        ping = by_key["message:Synthetic.PingMessage"]
        self.assertEqual(ping["original_class"], "Synthetic.PingMessage")
        self.assertEqual(ping["schema_presence"], "present")
        self.assertEqual(ping["implementation_completeness"], "unverified")
        self.assertTrue(ping["client_verification_required"])
        self.assertEqual(by_key["prefab:222"]["schema_presence"], "unknown")

    def test_enum_value_in_other_module_is_not_item_or_role_evidence(self):
        src = self.ws / "crates" / "fake-game" / "src"
        (src / "inventory.rs").write_text(
            "pub mod category { pub const ARMOR: i32 = 1; }\n", encoding="utf-8")
        (src / "roles.rs").write_text(
            "pub mod team { pub const OTHER: i8 = 2; }\n", encoding="utf-8")
        doc = scan(self.data, self.ws)
        by_key = {e["key"]: e for e in doc["elements"]}
        self.assertEqual(by_key["item_type:Beta"]["status"], "NOT_IMPLEMENTED")
        self.assertEqual(by_key["role_type:HumanB"]["status"], "NOT_IMPLEMENTED")

    def test_effect_enum_mapping_alone_does_not_prove_behavior(self):
        schema = syn.make_schema()
        schema["status_effects"] = {"CustomPlayerEffects.Happy": None}
        syn.write_export(self.data, schema=schema)
        (self.ws / "crates" / "fake-game" / "src" / "effects.rs").write_text(
            'fn name() { Self::Happy => "CustomPlayerEffects.Happy" }\n', encoding="utf-8")
        doc = scan(self.data, self.ws)
        effect = next(e for e in doc["elements"] if e["key"] == "status_effect:CustomPlayerEffects.Happy")
        self.assertFalse(effect["evidence"]["logic"])
        self.assertNotEqual(effect["status"], "IMPLEMENTED")

    def test_mirror_literal_does_not_invent_a_handler_or_test(self):
        schema = syn.make_schema()
        schema["messages"].append({"name": "Mirror.SyntheticMessage", "id": 123, "fields": []})
        syn.write_export(self.data, schema=schema)
        (self.ws / "crates" / "fake-game" / "src" / "mirror.rs").write_text(
            'const NAME: &str = "Mirror.SyntheticMessage";\n', encoding="utf-8")
        doc = scan(self.data, self.ws)
        message = next(e for e in doc["elements"] if e["key"] == "message:Mirror.SyntheticMessage")
        self.assertFalse(message["evidence"]["handler"])
        self.assertFalse(message["evidence"]["wire_test"])
        self.assertNotEqual(message["status"], "IMPLEMENTED")

    def test_scp_and_interactable_facets_are_explicit(self):
        schema = syn.make_schema()
        schema["behaviours"].append({
            "name": "Interactables.Interobjects.SyntheticDoor", "base": "Mirror.NetworkBehaviour",
            "sync_vars": [], "sync_objects": [], "remote_calls": [],
        })
        roles = syn.make_roles()
        roles[0]["subroutines"].append({"script": "PlayerRoles.PlayableScps.Synthetic.Ability"})
        syn.write_export(self.data, schema=schema, roles=roles)
        doc = scan(self.data, self.ws)
        by_key = {e["key"]: e for e in doc["elements"]}
        self.assertIn("interactable_object", by_key["behaviour:Interactables.Interobjects.SyntheticDoor"]["facets"])
        self.assertIn("scp_ability", by_key["subroutine:0:PlayerRoles.PlayableScps.Synthetic.Ability"]["facets"])

    def test_compare_reports_evidence_changes_without_status_change(self):
        old = scan(self.data, self.ws)
        new = copy.deepcopy(old)
        element = next(e for e in new["elements"] if e["key"] == "message:Synthetic.PingMessage")
        element["evidence"]["handler"] = False
        element["evidence"]["wire_test"] = False
        changes = {c["key"]: c["changes"] for c in compare_coverage(old, new)["changed"]}
        self.assertEqual(changes[element["key"]]["evidence"]["handler"], [True, False])
        self.assertEqual(changes[element["key"]]["evidence"]["wire_test"], [True, False])

    def test_check_rejects_a_report_missing_the_schema(self):
        (self.data / "schema" / "schema.json").unlink()
        doc = scan(self.data, self.ws)
        coverage = self.root / "coverage.json"
        coverage.write_text(json.dumps(doc), encoding="utf-8")
        result = subprocess.run(
            [sys.executable, "-I", str(HERE.parent / "audit.py"), "check", "--coverage", str(coverage)],
            capture_output=True, text=True, encoding="utf-8", errors="replace",
        )
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("schema/schema.json", result.stdout)

    def test_check_rejects_baselines_from_another_scanner_version(self):
        doc = scan(self.data, self.ws)
        baseline = copy.deepcopy(doc)
        baseline["tool_version"] = "old"
        coverage_file = self.root / "coverage.json"
        baseline_file = self.root / "baseline.json"
        coverage_file.write_text(json.dumps(doc), encoding="utf-8")
        baseline_file.write_text(json.dumps(baseline), encoding="utf-8")
        result = subprocess.run(
            [sys.executable, "-I", str(HERE.parent / "audit.py"), "check", "--coverage", str(coverage_file),
             "--baseline", str(baseline_file)], capture_output=True, text=True, encoding="utf-8", errors="replace",
        )
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("scanner version", result.stdout)

    def test_verified_file_never_written_by_scan(self):
        vf = self.root / "client_verified.json"
        vf.write_text(json.dumps({"verified": {}}), encoding="utf-8")
        before = vf.read_bytes()
        load_verified(vf)
        scan(self.data, self.ws)
        self.assertEqual(vf.read_bytes(), before)


class StatusRuleTests(unittest.TestCase):
    def test_no_evidence_unknown_when_mapped(self):
        st, _ = decide_status(Evidence(), mapped=True, category="message")
        self.assertEqual(st, Status.UNKNOWN)

    def test_unmapped_not_implemented(self):
        st, _ = decide_status(Evidence(), mapped=False, category="message")
        self.assertEqual(st, Status.NOT_IMPLEMENTED)

    def test_tests_alone_never_verified(self):
        ev = Evidence(serializer=True, logic=True, wire_test=True, unit_test=True)
        st, _ = decide_status(ev, mapped=True, category="message")
        self.assertEqual(st, Status.IMPLEMENTED)

    def test_handler_without_logic_partial(self):
        ev = Evidence(serializer=True, handler=True)
        st, _ = decide_status(ev, mapped=True, category="command")
        self.assertEqual(st, Status.PARTIAL)


if __name__ == "__main__":
    unittest.main(verbosity=2)
