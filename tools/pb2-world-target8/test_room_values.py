"""Regression checks for the two private PB2 authored-state reports."""
import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import room_sync
import room_values


class Tests(unittest.TestCase):
    def test_invalid_prefix(self):
        for args in [(2, 0, 0), (0, -1, 0), (0, 0, -1), (0, 0, float("nan"))]:
            with self.assertRaises(ValueError):
                room_sync.settings(dict(zip(("syncDirection", "syncMode", "syncInterval"), args)))

    def test_slots(self):
        slots = [s for row in sync["rows"] for s in row["ordered_components"]]
        self.assertEqual(len(slots), 450)
        self.assertEqual(len({s["component"] for s in slots}), 422)
        self.assertEqual(sum(s["sync_interval"] == 0 for s in slots), 104)
        self.assertFalse(sync["complete_runtime"] or values["complete_runtime"])

    def test_contract_coverage(self):
        types = {x["name"]: x for x in contract["contracts"]["behaviours"]}
        components = values["components"]
        self.assertEqual(len(components), 370)
        self.assertEqual(sum(len(s["authored"]) for s in components.values()), 899)
        for record in components.values():
            fields = room_values.declared(types, record["type"])
            authored = record["authored"]
            self.assertTrue(set(authored).isdisjoint(record["absent"]))
            self.assertEqual(set(fields), set(authored).union(record["absent"]))
            if record["type"] == "SqueakSpawner":
                self.assertEqual(record["absent"], ["syncSpawn"])
            if record["type"].endswith(".BreakableDoor"):
                self.assertIn("DoorId", authored)
                self.assertIn("_destroyed", record["absent"])
            if record["type"] == "RoomLightController":
                self.assertEqual(set(authored["OverrideColor"]), set("rgba"))


if __name__ == "__main__":
    sync, values, contract = [json.loads(Path(p).read_bytes()) for p in sys.argv[1:]]
    unittest.main(argv=sys.argv[:1])
