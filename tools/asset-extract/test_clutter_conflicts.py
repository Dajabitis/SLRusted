"""Synthetic exact provenance and native signed-size-vector controls."""
import math
import unittest
from clutter_conflicts import MARKER, bind_targets, bounds_local
from enrich_clutter_conflicts import bind_existing


def row(x, marker=None):
    value = {"layer": 0, "trigger": False, "shape": "box", "path": "same name",
             "identity": "connector", "identity_source": "root:1", "center": [0, 0, 0],
             "size": [1, 1, 1], "matrix": [1, 0, 0, x, 0, 1, 0, 0, 0, 0, 1, 0]}
    if marker is not None:
        value[MARKER] = marker
    return value


TARGET = {"source": "target:1", "center": [0, 0, 0], "size_vector": [1, 1, 1]}


class ClutterConflictsTests(unittest.TestCase):
    def test_exact_target_ancestry_preserves_same_name_sibling_and_row_order(self):
        exported = [row(0, "target:1"), row(2)]
        targets = bind_targets(exported, [TARGET])
        self.assertNotIn(MARKER, exported[0])
        self.assertEqual(targets[0]["collider_indices"], [0])
        reordered = [row(2), row(0)]
        bound = bind_existing(reordered, [], exported, [], targets)
        self.assertEqual(bound[0]["collider_indices"], [1])
        self.assertEqual(bound[0]["row_bindings"][0]["matrix"], reordered[1]["matrix"])

    def test_ambiguous_or_different_row_is_not_bound(self):
        fresh = [row(0, "target:1"), row(0)]
        targets = bind_targets(fresh, [TARGET])
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            bind_existing([row(0), row(0)], [], fresh, [], targets)
        with self.assertRaisesRegex(ValueError, "changed"):
            bind_existing([row(1), row(0)], [], fresh, [], targets)

    def test_nonordinary_target_metadata_is_not_exported(self):
        target = row(0, "target:1")
        target["trigger"] = True
        with self.assertRaisesRegex(ValueError, "non-decorative"):
            bind_targets([target], [TARGET])

    def test_signed_size_preserved_until_world_transform(self):
        q = [0, math.sqrt(0.5), 0, math.sqrt(0.5)]
        value = bounds_local({"m_Center": {"x": 1, "y": 0, "z": 0},
                              "m_Extent": {"x": 2, "y": 1, "z": 3}}, [3, 0, 0], q)
        for actual, expected in zip(value["center"], [3, 0, -1]):
            self.assertAlmostEqual(actual, expected)
        for actual, expected in zip(value["size_vector"], [6, 2, -4]):
            self.assertAlmostEqual(actual, expected)


if __name__ == "__main__":
    unittest.main()