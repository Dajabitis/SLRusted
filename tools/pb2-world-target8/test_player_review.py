"""Regression checks for the review cohort and separately scoped Player fields."""
import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import join_ordinary as join


class Cases(unittest.TestCase):
    def test_positions(self):
        slots = player["all_slots"]
        self.assertEqual(len(slots), 24)
        self.assertEqual([x["index"] for x in slots], list(range(24)))
        self.assertEqual([x["index"] for x in slots if x["scope"] != "gameplay"],
                         [0, 7, 8, 9, 11, 12, 13, 15, 21])
        self.assertEqual([x["index"] for x in slots if x["sync_mode"]], [17])
        self.assertEqual([x["index"] for x in slots if x["sync_interval"] == 0], [2])
        self.assertTrue(all(x["enabled"] and x["sync_direction"] == 0 for x in slots))
        self.assertEqual([x for x in slots if x["scope"] == "gameplay"], player["known_slots"])
        for x in slots:
            if x["scope"] != "gameplay":
                self.assertFalse({"authored", "absent", "settings", "effects"} & x.keys())

    def test_player_fields(self):
        self.assertEqual(sum(len(s["authored"]) for s in player["known_slots"]), 7)
        self.assertEqual(sum(len(s["absent"]) for s in player["known_slots"]), 10)
        self.assertEqual([s["index"] for s in player["known_slots"] if s["registry_excluded"]], [20])
        settings = player["all_slots"][5]["settings"]
        self.assertEqual((settings["minTime"], settings["maxTime"], len(settings["ambient_cues"])), (50, 80, 32))
        effects = player["all_slots"][2]["effects"]
        self.assertEqual(len(effects), 81)
        self.assertEqual(len({s["script"] for s in effects} & data["sections"]["status_effects"].keys()), 77)
        self.assertEqual(sum("time_between_ticks" in x for x in effects), 18)
        self.assertEqual(sorted(len(x["cola_stacks"]) for x in effects if "cola_stacks" in x), [3, 4])

    def test_reject_missing_sync_field(self):
        slot = dict(player["all_slots"][19], absent=[])
        types = {x["name"]: x for x in data["contracts"]["behaviours"]}
        with self.assertRaises(ValueError):
            join.validate_slot(types, slot)

    def test_separation(self):
        self.assertIs(data["complete_runtime"], False)
        self.assertEqual(len(data["owners"]), 580)
        self.assertEqual(len(data["registered_writers"]), 169)
        self.assertEqual(len(data["message_catalog"]), 112)
        names = {x["name"] for x in data["contracts"]["behaviours"]}
        self.assertEqual(len(names), 127)
        self.assertEqual([x["index"] for x in player["all_slots"] if x["script"] not in names], [7, 8, 15])


if __name__ == "__main__":
    data = json.loads(Path(sys.argv[1]).read_bytes())
    player = data["owners"]["resources.assets:78142"]
    unittest.main(argv=sys.argv[:1])
