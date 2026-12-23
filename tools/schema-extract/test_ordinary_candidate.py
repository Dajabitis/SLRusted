"""Synthetic in-memory checks, no usable stock schema or proprietary input is generated."""
import copy
import importlib.util
import pathlib
import tempfile
import unittest

spec = importlib.util.spec_from_file_location("preflight", pathlib.Path(__file__).with_name("check_ordinary_candidate.py"))
preflight = importlib.util.module_from_spec(spec)
spec.loader.exec_module(preflight)


def sample():
    s = {"enums": [{"name": "Demo", "values": [{"name": "Alias", "value": 1}]}],
         "status_effects": {"Ordinary": None, "Winter": {"holidays": [2]}},
         "item_weights": {"Coin": {"kind": "constant", "value": 2.5}},
         "holiday_items": {"Ball": {"source": "serialized", "field": "season"}}}
    # Non-stock synthetic placeholders are for shape-only checks in this unit test, never written.
    c = {**copy.deepcopy(s), "game_version": "15.0.0", "messages": [{"name": "fixture", "id": 1}],
         "behaviours": [{"name": "fixture", "is_abstract": False, "overrides_on_serialize": False, "sync_vars": [], "sync_objects": [], "remote_calls": []}], "writers": {"fixture": "example"}, "generated_writers": {"fixture": [{"call": "example"}]}}
    return c, s


class PreflightTests(unittest.TestCase):
    def test_scoped_positive(self):
        c, s = sample()
        c["enums"][0]["underlying"] = "Example"
        c["status_effects"]["Winter"]["source"] = "code"
        c["item_weights"]["Coin"]["ignored_by_runtime"] = 1
        preflight.check(c,s)
        c["item_weights"]["Coin"]["value"] = 2
        s["item_weights"]["Coin"]["value"] = 2.0
        preflight.check(c,s)

    def test_short_name_shadow_refused_in_either_order(self):
        for before in (False, True):
            c, s = sample()
            for obj in (s, c):
                obj["enums"][0]["name"] = "InventorySystem.Items.ItemType"
            idx = 0 if before else len(c["enums"])
            c["enums"].insert(idx, {"name": "test.shadows.ItemType", "values": []})
            with self.subTest(before=before), self.assertRaisesRegex(ValueError, "ambiguous ordinary enum"):
                preflight.check(c, s)
        # Homonyms outside the scoped contract are not evidence of a protocol defect.
        c, s = sample()
        c["enums"].extend([{"name":"unrelated.first.Other", "values":[]},
                           {"name":"unrelated.second.Other", "values":[]}])
        preflight.check(c, s)

    def test_non_object_nested_envelopes_refused(self):
        for key in ("sync_vars", "sync_objects", "remote_calls"):
            for invalid in (None, 42, "not a record", []):
                c, s = sample()
                c["behaviours"][0][key].append(invalid)
                with self.subTest(key=key, invalid=invalid), self.assertRaises(ValueError):
                    preflight.check(c, s)

    def test_partial_or_empty_families_refused(self):
        for key in preflight.FAMILIES:
            c, s = sample()
            c[key].clear()
            with self.subTest(key=key), self.assertRaises(ValueError):
                preflight.check(c,s)
        c,s = sample()
        c["complete_runtime"] = False
        with self.assertRaises(ValueError):
            preflight.check(c,s)

    def test_exact_ordinary_semantics(self):
        changes = (
            lambda c: c["messages"][0].update(id=True),
            lambda c: c.update(game_version="15.0.0-public-beta-2-example"),
            lambda c: c["enums"][0]["values"][0].update(value=True),
            lambda c: c["enums"].append(c["enums"][0]),
            lambda c: c["status_effects"].update(Winter={"holiday_rule": {"holidays": [2]}}),
            lambda c: c["status_effects"].pop("Ordinary"),
            lambda c: c["item_weights"]["Coin"].update(value=4.5),
            lambda c: c["holiday_items"]["Ball"].pop("field"),
        )
        for f in changes:
            c,s=sample()
            f(c)
            with self.assertRaises(ValueError):
                preflight.check(c,s)

    def test_pin_and_duplicate_errors(self):
        import hashlib
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d)/"input"
            raw = b'{"a":1,"a":2}'
            p.write_bytes(raw)
            for pin in ("x", "00"*32, hashlib.sha256(raw).hexdigest()):
                with self.assertRaises(ValueError):
                    preflight.checked_json(p,pin)


if __name__ == "__main__":
    unittest.main()
