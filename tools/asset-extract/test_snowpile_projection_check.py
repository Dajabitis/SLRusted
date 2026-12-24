import copy
import unittest

from snowpile_projection_check import check


class SnowpileProjectionTests(unittest.TestCase):
    def setUp(self):
        item = dict(path="room/child", source_key="asset:1", active=False, active_self=True,
                    local_position=[0, 0, 0], local_rotation=[0, 0, 0, 1], local_scale=[1, 1, 1])
        self.mapgen = {"rooms": {"asset:3": {"identities": [copy.deepcopy(item)]}}}
        self.row = dict(item, room_key="asset:3", components=[
            dict(script="Snowpile", component_source="asset:2",
                 settings=dict(_remainingUses=3, _regenerate=False, _regenerationDuration=40.0))])
        self.projection = dict(nested=[self.row], complete_runtime=False)

    def test_scoped_authored_read(self):
        self.assertEqual(check(self.mapgen, self.projection), {"asset:1": (3, False, 40.0)})

    def test_wrong_owner_and_placement(self):
        for field, value in [("room_key", "wrong"), ("path", "other/child"), ("active", True)]:
            with self.subTest(field=field):
                bad = copy.deepcopy(self.projection)
                bad["nested"][0][field] = value
                with self.assertRaises(ValueError):
                    check(self.mapgen, bad)

    def test_repeated_source_and_bad_scalar(self):
        self.projection["nested"].append(copy.deepcopy(self.row))
        with self.assertRaises(ValueError):
            check(self.mapgen, self.projection)
        self.projection["nested"].pop()
        self.row["components"][0]["settings"]["_remainingUses"] = True
        with self.assertRaises(ValueError):
            check(self.mapgen, self.projection)

    def test_no_promotion(self):
        self.projection["complete_runtime"] = True
        with self.assertRaises(ValueError):
            check(self.mapgen, self.projection)

    def test_strict_projection_and_owner_types(self):
        for field, value in [("active", 0), ("active_self", 1),
                             ("local_rotation", [0, 0, 0, True]),
                             ("local_scale", [1, False, 1]),
                             ("local_position", [0, float("inf"), 0]),
                             ("local_rotation", [0, 0, 1]),
                             ("local_scale", [1, -1, 1]),
                             ("local_rotation", [1, 0, 0, 0])]:
            for side in ("owner", "projection"):
                with self.subTest(field=field, value=value, side=side):
                    mapping, projection = copy.deepcopy((self.mapgen, self.projection))
                    data = (mapping["rooms"]["asset:3"]["identities"][0] if side == "owner"
                            else projection["nested"][0])
                    data[field] = value
                    with self.assertRaises(ValueError):
                        check(mapping, projection)
