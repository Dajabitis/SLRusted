"""Regression tests for the version diff (synthetic fixtures only).

Run: python -I tools/version-diff/tests/test_diff.py
"""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
# reuse the audit tool's synthetic builders (committed fixtures, no game data)
sys.path.insert(0, str(HERE.parent.parent / "protocol-audit" / "tests"))

import synthetic as syn  # noqa: E402
from vdiff.engine import (  # noqa: E402
    diff_behaviours,
    diff_enums,
    diff_exports,
    diff_identities,
    diff_items,
    diff_messages,
    diff_remote_calls,
    diff_roles,
    diff_serializers,
    summarize,
)
from vdiff.load import load_export  # noqa: E402


def severities(changes, name_part: str) -> list[str]:
    return [c.severity for c in changes if name_part in c.name]


class DiffTests(unittest.TestCase):
    def test_identical_exports_zero_changes(self):
        old, new = syn.make_schema(), syn.make_schema()
        self.assertEqual(diff_messages(old, new), [])
        self.assertEqual(diff_remote_calls(old, new), [])
        self.assertEqual(diff_behaviours(old, new), [])
        self.assertEqual(diff_enums(old, new), [])

    def test_new_message_id(self):
        changes = diff_messages(syn.make_schema(), syn.mutated("new_message"))
        added = [c for c in changes if c.kind == "added"]
        self.assertEqual(len(added), 1)
        self.assertIn("ExtraMessage", added[0].name)

    def test_removed_message_breaking(self):
        changes = diff_messages(syn.make_schema(), syn.mutated("removed_message"))
        self.assertEqual(severities(changes, "RemovedMessage"), ["BREAKING"])

    def test_rpc_hash_change_breaking(self):
        changes = diff_remote_calls(syn.make_schema(), syn.mutated("rpc_hash"))
        # old signature removed, new added (signature text changed => hash changed)
        self.assertTrue(any(c.severity == "BREAKING" for c in changes))
        self.assertTrue(any("RpcNotify" in c.name for c in changes))

    def test_payload_change_breaking(self):
        changes = diff_messages(syn.make_schema(), syn.mutated("payload"))
        rows = [c for c in changes if c.name == "Synthetic.PingMessage"]
        self.assertTrue(rows)
        self.assertTrue(all(c.severity == "BREAKING" for c in rows))

    def test_dirty_bit_layout_breaking(self):
        changes = diff_behaviours(syn.make_schema(), syn.mutated("dirty_bit"))
        rows = [c for c in changes if c.area == "syncvars"]
        self.assertTrue(rows)
        self.assertTrue(all(c.severity == "BREAKING" for c in rows))

    def test_enum_numeric_value_breaking(self):
        changes = diff_enums(syn.make_schema(), syn.mutated("enum_value"))
        rows = [c for c in changes if "Beta" in c.name]
        self.assertEqual([c.severity for c in rows], ["BREAKING"])
        self.assertEqual(rows[0].old, 1)
        self.assertEqual(rows[0].new, 7)

    def test_reordered_schema_no_changes(self):
        new = syn.mutated("reorder")
        old = syn.make_schema()
        self.assertEqual(diff_messages(old, new), [])
        self.assertEqual(diff_remote_calls(old, new), [])
        self.assertEqual(diff_behaviours(old, new), [])
        self.assertEqual(diff_enums(old, new), [])

    def test_custom_writer_change_breaking(self):
        changes = diff_serializers(syn.make_schema(), syn.mutated("custom_writer"))
        rows = [c for c in changes if c.name == "Synthetic.Custom"]
        self.assertEqual([c.severity for c in rows], ["BREAKING"])

    def test_prefab_asset_id_change(self):
        old = syn.make_identities()
        new = syn.make_identities()
        new["prefabs"][0]["asset_id"] = 999
        changes = diff_identities(old, new)
        self.assertTrue(any(c.severity == "BREAKING" and c.kind == "removed" for c in changes))
        self.assertTrue(any(c.kind == "added" for c in changes))
        nested_old = syn.make_identities()
        nested_new = syn.make_identities()
        nested_new["nested"][0]["asset_id"] = 888
        changes = diff_identities(nested_old, nested_new)
        rows = [c for c in changes if "assetId" in c.name]
        self.assertEqual([c.severity for c in rows], ["BREAKING"])

    def test_scene_id_change(self):
        old = syn.make_identities()
        new = syn.make_identities()
        new["scene"][0]["scene_id"] = "00000000000000B2"
        changes = diff_identities(old, new)
        self.assertTrue(any(c.severity == "BREAKING" for c in changes))

    def test_added_item_type(self):
        old = syn.make_items()
        new = syn.make_items()
        new["items"].append({"item_type": 2, "script": "Synthetic.Items.Gamma", "category": 1,
                             "fields": {}, "pickup": {"asset_id": 777}})
        changes = diff_items(old, new)
        rows = [c for c in changes if c.kind == "added"]
        self.assertEqual(len(rows), 1)
        self.assertIn("Gamma", rows[0].name)

    def test_removed_role_breaking(self):
        old = syn.make_roles()
        new = [r for r in syn.make_roles() if r["role"] != 2]
        changes = diff_roles(old, new)
        rows = [c for c in changes if c.kind == "removed" and "RoleTypeId 2" in c.name]
        self.assertEqual([c.severity for c in rows], ["BREAKING"])

    def test_subroutine_order_breaking(self):
        old = syn.make_roles()
        new = syn.make_roles()
        new[0]["subroutines"] = list(reversed(new[0]["subroutines"]))
        changes = diff_roles(old, new)
        rows = [c for c in changes if c.area == "subroutines"]
        self.assertEqual([c.severity for c in rows], ["BREAKING"])
        self.assertEqual(rows[0].kind, "reordered")

    def test_room_path_id_key_is_noise(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            old_dir, new_dir = root / "old", root / "new"
            new_mapgen = syn.make_mapgen()
            room = new_mapgen["rooms"].pop("synthetic.assets:1001")
            new_mapgen["rooms"]["synthetic.assets:2002"] = room
            syn.write_export(old_dir)
            syn.write_export(new_dir, mapgen=new_mapgen)
            old, new = load_export(old_dir, "old"), load_export(new_dir, "new")
            changes = diff_exports(old, new)
            significant = [c for c in changes if c.severity != "NOISE"]
            self.assertEqual(significant, [])
            self.assertTrue(any(c.severity == "NOISE" for c in changes))

    def test_balance_field_behavior_not_breaking(self):
        old = syn.make_items()
        new = syn.make_items()
        new["items"][0]["fields"]["_weight"] = 0.9
        changes = diff_items(old, new)
        rows = [c for c in changes if "_weight" in c.name or "fields" in c.name]
        self.assertTrue(rows)
        self.assertTrue(all(c.severity == "BEHAVIOR" for c in rows))

    def test_collider_layer_matrix_breaking(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            old_dir, new_dir = root / "old", root / "new"
            new_colliders = syn.make_colliders()
            new_colliders["collision_matrix"][1][1] = True
            syn.write_export(old_dir)
            syn.write_export(new_dir, colliders=new_colliders)
            old, new = load_export(old_dir, "old"), load_export(new_dir, "new")
            changes = diff_exports(old, new)
            rows = [c for c in changes if c.name == "collision_matrix"]
            self.assertEqual([c.severity for c in rows], ["BREAKING"])

    def test_corrupt_json_warns_not_crashes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            old_dir, new_dir = root / "old", root / "new"
            syn.write_export(old_dir)
            syn.write_export(new_dir)
            (new_dir / "schema" / "schema.json").write_text("{corrupt", encoding="utf-8")
            old, new = load_export(old_dir, "old"), load_export(new_dir, "new")
            self.assertTrue(new.warnings)
            changes = diff_exports(old, new)  # must not raise
            self.assertIsInstance(changes, list)

    def test_missing_world_part(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            old_dir, new_dir = root / "old", root / "new"
            syn.write_export(old_dir)
            syn.write_export(new_dir)
            (new_dir / "world" / "items.json").unlink()
            old, new = load_export(old_dir, "old"), load_export(new_dir, "new")
            self.assertIn("world/items.json", new.missing)
            changes = diff_exports(old, new)
            self.assertFalse(any(c.area == "items" for c in changes))

    def test_unicode_and_null_values(self):
        old = syn.make_schema()
        new = syn.mutated("payload")
        new["messages"][0]["fields"].append({"name": "Поле", "type": "System.String"})
        changes = diff_messages(old, new)
        text = json.dumps([c.to_dict() for c in changes], ensure_ascii=False)
        self.assertIn("Поле", text)
        self.assertIsInstance(json.loads(text), list)

    def test_impact_hints_present(self):
        changes = diff_messages(syn.make_schema(), syn.mutated("removed_message"))
        for c in changes:
            self.assertTrue(c.rust_modules)
            self.assertTrue(c.retest)

    def test_summary_counts(self):
        changes = diff_messages(syn.make_schema(), syn.mutated("removed_message"))
        s = summarize(changes)
        self.assertEqual(s["counts"]["BREAKING"], len(s["breaking"]))


if __name__ == "__main__":
    unittest.main(verbosity=2)