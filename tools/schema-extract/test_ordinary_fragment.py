import copy
import importlib.util
import pathlib
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("pb2", pathlib.Path(__file__).with_name("ordinary_fragment.py"))
pb2 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pb2)


def sample():
    enums = [{"name": "MapGeneration.Holidays.HolidayType", "values": [
        {"name": "First", "value": -1}, {"name": "Second", "value": 2}, {"name": "Alias", "value": 2}]}]
    rare = {"present": True, "supported": True, "holiday_rule": {"source": "code", "holidays": [2]}}
    a = {"game_version": pb2.VERSION, "steam_build_id": pb2.BUILD, "source_inventory_sha256": pb2.INVENTORY,
         "version_evidence_sha256": pb2.VERSION_EVIDENCE, "complete_runtime": False, "unavailable": [],
         "enums": enums, "status_effects": {"Normal": {"present": True, "supported": True}, "Rare": rare},
         "item_weights": {"Coin": {"kind": "constant", "declared_in": "Coin", "value": .5}},
         "holiday_items": {"Ball": {"source": "serialized", "field": "season", "declared_in": "Ball"}}}
    b = {k: copy.deepcopy(a[k]) for k in ("game_version", "source_inventory_sha256", "item_weights", "holiday_items", "enums")}
    b["scope"] = "ordinary-items-only; not full production schema"
    b["item_weights"]["Glove"] = {"kind": "computed", "declared_in": "Glove"}
    return a, b


class FragmentTests(unittest.TestCase):
    def test_rust_dto_shapes_and_no_substitute(self):
        a, b = sample()
        f = pb2.make_fragment(a, b)
        self.assertIs(f["complete_runtime"], False)
        self.assertEqual(f["provenance"]["build_label"], pb2.VERSION)
        s = f["sections"]
        self.assertEqual(set(s), {"enums", "item_weights", "holiday_items", "status_effects"})
        self.assertEqual(s["status_effects"], {"Normal": None, "Rare": {"holidays": [2]}})
        self.assertEqual(s["enums"], a["enums"])
        self.assertEqual(s["holiday_items"]["Ball"], {"source": "serialized", "field": "season"})
        self.assertEqual(s["item_weights"]["Glove"], {"kind": "computed", "declared_in": "Glove"})

    def test_ambiguous_or_unobserved_holidays_refused(self):
        for value in (None, {}, {"source": "serialized"}, {"source": "code", "holidays": []},
                      {"source": "code", "holidays": [True]}, {"source": "code", "holidays": [4]}):
            with self.subTest(value=value), self.assertRaises(ValueError):
                pb2.effect_dto({"present": True, "supported": True, "holiday_rule": value}, {-1, 2})

    def test_conflicting_inputs_refused(self):
        for mutate in (lambda b: b.update(game_version="PB1"),
                       lambda b: b["enums"][0]["values"].reverse(),
                       lambda b: b["enums"].append(b["enums"][0]),
                       lambda b: b["item_weights"]["Coin"].update(value=42),
                       lambda b: b["holiday_items"].clear()):
            a,b = sample()
            mutate(b)
            with self.assertRaises(ValueError):
                pb2.make_fragment(a,b)

    def test_wrong_hash_refused_before_writing(self):
        with tempfile.TemporaryDirectory() as d:
            root = pathlib.Path(d)
            p = root/"input"
            p.write_bytes(b"{}")
            with self.assertRaises(ValueError):
                pb2.export(p, p, root)
            self.assertEqual(list(root.iterdir()), [p])

    def test_refuses_to_replace_valid_existing_file(self):
        with tempfile.TemporaryDirectory() as d:
            root = pathlib.Path(d)
            target = root/pb2.FILENAME
            target.write_bytes(b"keep")
            with patch.object(pb2, "pinned_input", side_effect=list(sample())), self.assertRaises(FileExistsError):
                pb2.export(root, root, root)
            self.assertEqual(list(root.iterdir()), [target])
            self.assertEqual(target.read_bytes(), b"keep")


if __name__ == "__main__":
    unittest.main()
