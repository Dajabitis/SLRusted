"""Tests for the private PB2 gate-pose enrichment boundary."""
from __future__ import annotations

import copy
import unittest

from enrich_gate_pry import enrich


def fixture() -> dict:
    return {"scene": [], "nested": [], "prefabs": [{
        "object": "Synthetic Gate",
        "asset_id": 1,
        "behaviours": [{
            "script": "Interactables.Interobjects.PryableDoor",
            "path": "Gate",
            "door": {"open_on_prying": False, "animation": {
                "open_time": 3,
                "panels": [],
                "compiled_curves": {"close": {"bindings": [{"attribute": 1}]}},
            }},
        }],
    }]}


def animation(data: dict) -> dict:
    return data["prefabs"][0]["behaviours"][0]["door"]["animation"]


class EnrichGatePryTests(unittest.TestCase):
    def test_is_additive_and_idempotent(self):
        base = fixture()
        draft = copy.deepcopy(base)
        authored = copy.deepcopy(base)
        animation(authored)["pry"] = {"clip": {"bindings": [{"attribute": 1}]}}
        self.assertEqual(enrich(draft, authored), 1)
        self.assertEqual(draft, authored)
        self.assertEqual(enrich(draft, authored), 1)
        animation(draft).pop("pry")
        self.assertEqual(draft, base)

    def test_rejects_mismatched_open_close_or_rotating_donor(self):
        base = fixture()
        for attribute in (1, 2):
            donor = copy.deepcopy(base)
            animation(donor)["open_time"] = 4
            animation(donor)["pry"] = {"clip": {"bindings": [{"attribute": attribute}]}}
            draft = copy.deepcopy(base)
            with self.assertRaises(ValueError):
                enrich(draft, donor)
            self.assertEqual(draft, base)


if __name__ == "__main__":
    unittest.main()
