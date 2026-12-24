"""Alarm markers belong to the enabled components of the identity itself."""

import sys
import unittest
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parent))
from identities import ALARM_COMPONENT, ALARM_SYNC, ALARM_TRIGGERS, _alarm_trigger_settings, local_alarm_markers, local_alarm_cohort, local_barbed_wire


class Component:
    def __init__(self, script, enabled=True):
        self.script = script
        self.type = SimpleNamespace(name="MonoBehaviour")
        self.enabled = enabled

    def get_raw_data(self):
        return bytes(12) + bytes([self.enabled])


def game_object(*components):
    return SimpleNamespace(m_Component=[
        SimpleNamespace(component=SimpleNamespace(deref=lambda item=item: item))
        for item in components
    ])


class AlarmIdentityTest(unittest.TestCase):
    def setUp(self):
        self.extractor = SimpleNamespace(script_name=lambda item: item.script)
        self.explosion, self.death = ALARM_TRIGGERS

    def settings(self, *scripts):
        return _alarm_trigger_settings(self.extractor, game_object(*scripts))

    def test_extracts_only_enabled_unique_same_object_triggers(self):
        sync, alarm = Component(ALARM_SYNC), Component(ALARM_COMPONENT)
        explosion, death = Component(self.explosion), Component(self.death)
        self.assertEqual(self.settings(sync, alarm, explosion, death), {
            "explosion_alarm_trigger": True, "death_alarm_trigger": True,
        })
        self.assertEqual(self.settings(sync, alarm, explosion, Component(self.death, False)), {
            "explosion_alarm_trigger": True,
        })
        self.assertEqual(self.settings(sync, alarm, explosion, Component(self.explosion)), {})
        self.assertEqual(self.settings(sync, explosion, death), {})
        self.assertEqual(self.settings(sync, Component(ALARM_COMPONENT, False), death), {})


class LocalAlarmMarkerTest(unittest.TestCase):
    def test_exact_cohort_rejects_mixed_and_duplicate_headers(self):
        import hashlib
        import json
        keys = {"source_key": "fixture:1", "room_key": "owner", "root": "room", "path": "room/alarm"}
        row = dict(keys, reviewed_alarm_header_group=True, category="requires_ordinary_exporter_support",
                   unknown_counts={}, known_gameplay_headers=[ALARM_COMPONENT, ALARM_SYNC, *ALARM_TRIGGERS],
                   known_container_headers=[], missing_native_enabled=[])
        fixture = {"complete_runtime": False, "rows": [row], "coverage": {"examined": 1}}
        digest = hashlib.sha256(json.dumps([keys], sort_keys=True, separators=(",", ":"),
                                           ensure_ascii=True).encode("utf-8")).hexdigest()
        self.assertEqual(local_alarm_cohort(fixture, digest), [row])
        row["unknown_counts"] = {"unreviewed_mono": 1}
        with self.assertRaisesRegex(ValueError, "unresolved"):
            local_alarm_cohort(fixture, digest)
        row["unknown_counts"] = {}
        row["known_gameplay_headers"].append(ALARM_COMPONENT)
        with self.assertRaisesRegex(ValueError, "unresolved"):
            local_alarm_cohort(fixture, digest)

    def test_only_reviewed_generic_flags_and_no_false_defaults(self):
        extractor = SimpleNamespace(script_name=lambda item: item.script)
        explosion, death = ALARM_TRIGGERS
        group = [Component(ALARM_SYNC), Component(ALARM_COMPONENT),
                 Component(explosion), Component(death, False)]
        self.assertEqual(local_alarm_markers(extractor, game_object(*group)),
                         ({"explosion_alarm_trigger": True, "death_alarm_trigger": False}, None))
        self.assertIsNone(local_alarm_markers(extractor, game_object(*group[:-1]))[0])
        group[0].enabled = False
        self.assertIsNone(local_alarm_markers(extractor, game_object(*group))[0])
        group[0].enabled = True
        group[2].enabled = 2
        self.assertIsNone(local_alarm_markers(extractor, game_object(*group))[0])
        group[2].enabled = True
        self.assertIsNone(local_alarm_markers(extractor, game_object(*group, group[2]))[0])
        opaque = Component("unreviewed")
        def forbidden():
            raise AssertionError("unknown payload must not be read")
        opaque.get_raw_data = forbidden
        self.assertEqual(local_alarm_markers(extractor, game_object(*group, opaque)),
                         (None, "unreviewed or duplicate direct component"))
        group[2].get_raw_data = lambda: b""
        self.assertEqual(local_alarm_markers(extractor, game_object(*group)),
                         (None, "generic component flag unavailable"))


class LocalBarbedWireTest(unittest.TestCase):
    def test_exact_owner_trigger_and_prior_comparison(self):
        root = "SurfaceZone_ArtPass"
        path = root + "/SZ_Offset/SZ_EXTERIOR/SZ_Exterior_Colliders/Barbed Wire"
        source, old = "sharedassets2.assets:1", "sharedassets2.assets:2"
        row = {"source_key": source, "room_key": "new", "root": root, "path": path,
               "known_gameplay_headers": ["Hazards.BarbedWireHazard"], "unknown_counts": {},
               "known_container_headers": [], "missing_native_enabled": [], "active_self": True,
               "category": "requires_ordinary_exporter_support", "associated_collider_count": 1,
               "associated_triggers": 1, "native_enabled": [{"type": "BoxCollider", "enabled": True}],
               "prior_comparison": {"template_source_match": "exact", "semantic_match": "unique",
                                    "prior_source_key": old}}
        def maps(owner, src):
            return {"rooms": {owner: {"prefab": root, "identities": [
                {"source_key": src, "path": path, "active": True}]}}}
        def boxes(owner, src):
            return {"prefabs": {"room:" + owner: [{"identity_source": src, "identity": path,
                    "path": path, "layer": 16, "trigger": True, "shape": "box",
                    "matrix": [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0], "center": [0, 0, 0], "size": [1, 1, 1]}]}}
        current = boxes("new", source)
        earlier = boxes("old", old)
        fixture = {"complete_runtime": False, "rows": [row]}
        args = (fixture, maps("new", source), current, maps("old", old), earlier)
        first = local_barbed_wire(*args)
        self.assertEqual(first, local_barbed_wire(*args))
        self.assertEqual(first["effect_duration_seconds"], 0.05)
        self.assertEqual(first["prior_geometry_comparison"], "equal")
        earlier["prefabs"]["room:old"][0]["size"] = [2, 1, 1]
        self.assertEqual(local_barbed_wire(*args)["prior_geometry_comparison"], "changed")
        current["prefabs"]["room:new"][0]["trigger"] = False
        with self.assertRaisesRegex(ValueError, "trigger box"):
            local_barbed_wire(*args)


if __name__ == "__main__":
    unittest.main()
