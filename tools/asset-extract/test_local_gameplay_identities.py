"""Synthetic local projection checks; no game files are loaded."""
import io
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from identities import (LOCAL_LIGHT, SCRIPT_IDENTITY, LOCAL_CHECKPOINT, LOCAL_DRIVER_PREFIX,
                        LOCAL_ELEVATORS, LOCAL_SUPPLEMENT, LOCAL_NEXT_SUPPLEMENT, _local_door_motion, _local_composite_gaps,
                        _local_supplement_settings, local_supplement_cohort, local_residual_cohort, extract_local_gameplay,
                        local_classifier_cohort, classify_local_headers, _classifier_prior, _open_on_prying)


def component(script, tree=None):
    return SimpleNamespace(type=SimpleNamespace(name="MonoBehaviour"), script=script, tree=tree,
                           assets_file=SimpleNamespace(name="fixture.assets"), path_id=100)


def room_row(path_id, label):
    return {"source_key": f"sharedassets2.assets:{path_id}", "path": f"Room/{label}",
            "object": label, "local_position": [0, 0, 0], "local_rotation": [0, 0, 0, 1],
            "local_scale": [1, 1, 1], "active": True, "active_self": True}



class PryOpenProvenanceTests(unittest.TestCase):
    def test_exact_pryable_door_reports_missing_field_without_changing_value(self):
        script = "Interactables.Interobjects.PryableDoor"
        for tree, expected, missing in (({}, False, True), ({"_openOnPrying": False}, False, False),
                                        ({"_openOnPrying": True}, True, False)):
            with self.subTest(tree=tree), patch("sys.stderr", new_callable=io.StringIO) as stderr:
                self.assertIs(_open_on_prying(tree, script, "GateDoor"), expected)
                self.assertEqual("lacks _openOnPrying" in stderr.getvalue(), missing)
        with patch("sys.stderr", new_callable=io.StringIO) as stderr:
            self.assertIs(_open_on_prying({}, "Interactables.Interobjects.BasicDoor", "Door"), False)
            self.assertEqual(stderr.getvalue(), "")

class LocalProjectionTests(unittest.TestCase):
    def setUp(self):
        self.mapgen = {"rooms": {"roomfixture": {"prefab": "Room",
                                                  "identities": [room_row(1, "Light"), room_row(2, "Other")]}}}
        self.colliders = {"prefabs": {"room:roomfixture": [
            {"path": "Room/Light/mesh", "identity": "Room/Light",
             "identity_source": "sharedassets2.assets:1",
             "matrix": [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0]},
        ]}}
        self.light = component(LOCAL_LIGHT, {"<PreventBlackouts>k__BackingField": True,
                                              "unrelated": "not exported"})
        self.other = component("Unsupported")
        self.reads = []
        self.refs = {}
        for path_id, label, components in [(1, "Light", [self.light, self.other]), (2, "Other", [self.other])]:
            identity = component(SCRIPT_IDENTITY, {"_assetId": 123, "unrelated": "not exported"})
            identity.go = SimpleNamespace(m_Name=label, m_Component=[
                SimpleNamespace(component=SimpleNamespace(deref=lambda item=item: item))
                for item in components
            ])
            self.refs[path_id] = identity
        asset = SimpleNamespace(name="sharedassets2.assets", objects=self.refs)
        self.ex = SimpleNamespace(load=lambda *names: SimpleNamespace(files={"fixture": asset}),
                                  script_name=lambda reader: reader.script,
                                  game_object=lambda reader: reader.go,
                                  typetree=self.read_tree, failures={})

    def read_tree(self, reader, script):
        self.assertIn(script, (LOCAL_LIGHT, SCRIPT_IDENTITY))
        self.reads.append(script)
        return reader.tree

    def project(self):
        with patch("identities._path_from_root", side_effect=lambda go: ("Room", f"Room/{go.m_Name}")):
            return extract_local_gameplay(self.ex, self.mapgen, self.colliders, {"custom": []})

    def test_selected_only_and_exact_owner(self):
        result = self.project()
        self.assertFalse(result["complete_runtime"])
        self.assertEqual(result["coverage"]["room_identity_sources"], 2)
        self.assertEqual(result["coverage"]["selected"], 1)
        self.assertEqual(result["coverage"]["excluded"], 1)
        self.assertEqual(result["nested"][0]["components"],
                         [{"script": LOCAL_LIGHT, "component_source": "fixture.assets:100",
                           "settings": {"<PreventBlackouts>k__BackingField": True}}])
        self.assertEqual(self.reads, [LOCAL_LIGHT, SCRIPT_IDENTITY])
        self.assertEqual(self.project(), result)

    def test_source_duplicates_and_missing_identity_rejected(self):
        self.mapgen["rooms"]["roomfixture"]["identities"].append(room_row(1, "Duplicate"))
        with self.assertRaisesRegex(ValueError, "duplicate room-local source"):
            self.project()
        self.mapgen["rooms"]["roomfixture"]["identities"].pop()
        del self.refs[2]
        with self.assertRaisesRegex(ValueError, "missing exact room-local identity"):
            self.project()

    def test_wrong_owner_and_malformed_source_rejected(self):
        self.colliders["prefabs"]["room:roomfixture"][0]["identity"] = "Room/Other"
        with self.assertRaisesRegex(ValueError, "exact collider owner/source mismatch"):
            self.project()
        self.mapgen["rooms"]["roomfixture"]["identities"][0]["source_key"] = "../wrong:1"
        with self.assertRaisesRegex(ValueError, "invalid room-local source key"):
            self.project()

    def test_missing_field_retained_without_default(self):
        self.light.tree = {}
        result = self.project()
        self.assertEqual(result["nested"][0]["components"][0]["settings"], {})
        self.assertEqual(result["missing_fields"][0]["field"], "<PreventBlackouts>k__BackingField")
        self.light.tree = {"<PreventBlackouts>k__BackingField": 2}
        with self.assertRaisesRegex(ValueError, "invalid room light flag"):
            self.project()


    def test_supplement_class_mismatch_is_excluded_without_typetree(self):
        cohort = [{"category": "audio_log", "source_key": "sharedassets2.assets:2",
                   "room_key": "roomfixture", "path": "Room/Other"}]
        with patch("identities._path_from_root", side_effect=lambda go: ("Room", f"Room/{go.m_Name}")):
            result = extract_local_gameplay(self.ex, self.mapgen, self.colliders, {"custom": []}, cohort)
        self.assertEqual(self.reads, [])
        self.assertEqual(result["coverage"]["eligible"], 1)
        self.assertEqual(result["coverage"]["outside_scope"], 1)
        self.assertEqual(result["coverage"]["selected"], 0)
        self.assertEqual(result["excluded"][0]["reason"], "direct class absent")
        cohort[0]["room_key"] = "wrong"
        with self.assertRaisesRegex(ValueError, "supplement owner/path mismatch"):
            extract_local_gameplay(self.ex, self.mapgen, self.colliders, {"custom": []}, cohort)


    def test_bowl_uses_only_exact_existing_collider_source_not_script_tree(self):
        self.other.script = LOCAL_NEXT_SUPPLEMENT["scp330"][1]
        self.colliders["prefabs"]["room:roomfixture"].append(
            {"path": "Room/Other/bowl", "identity": "Room/Other",
             "identity_source": "sharedassets2.assets:2", "shape": "box",
             "matrix": [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0]})
        cohort = [{"category": "scp330", "source_key": "sharedassets2.assets:2",
                   "room_key": "roomfixture", "path": "Room/Other"}]
        with patch("identities._path_from_root", side_effect=lambda go: ("Room", f"Room/{go.m_Name}")):
            result = extract_local_gameplay(self.ex, self.mapgen, self.colliders, {"custom": []}, cohort)
        self.assertEqual(self.reads, [SCRIPT_IDENTITY])
        self.assertEqual(result["nested"][0]["components"][0]["settings"]["bowl_colliders"],
                         [{"collider_index": 1, "path": "Room/Other/bowl", "shape": "box"}])


    def test_residual_reuses_locker_and_dispatches_snowpile_without_unknown_reads(self):
        self.mapgen["rooms"]["roomfixture"]["lockers"] = [{"path": "Room/Light"}]
        self.other.script = "Snowpile"
        self.other.tree = {"_remainingUses": 2, "_regenerate": 0, "_regenerationDuration": 3.5,
                           "unrelated": "not exported"}
        def read(reader, script):
            self.reads.append(script)
            self.assertIn(script, ("Snowpile", SCRIPT_IDENTITY))
            return reader.tree
        self.ex.typetree = read
        cohort = [{"source_key": f"sharedassets2.assets:{i}", "room_key": "roomfixture",
                   "path": f"Room/{name}"} for i, name in ((1, "Light"), (2, "Other"))]
        with patch("identities._path_from_root", side_effect=lambda go: ("Room", f"Room/{go.m_Name}")):
            result = extract_local_gameplay(self.ex, self.mapgen, self.colliders, {"custom": []},
                                            residual=cohort)
        self.assertEqual(self.reads, ["Snowpile", SCRIPT_IDENTITY])
        self.assertEqual(result["coverage"]["reused"], 1)
        self.assertEqual(result["coverage"]["examined"], 1)
        self.assertEqual(result["coverage"]["selected"], 1)
        self.assertEqual(result["reused_mapgen_lockers"][0]["source_key"], "sharedassets2.assets:1")
        self.assertEqual(result["nested"][0]["components"][0]["settings"],
                         {"_remainingUses": 2, "_regenerate": False, "_regenerationDuration": 3.5})

    def test_residual_duplicate_reviewed_header_excluded_without_typetree(self):
        self.mapgen["rooms"]["roomfixture"]["lockers"] = []
        self.other.script = "Snowpile"
        self.refs[2].go.m_Component.append(self.refs[2].go.m_Component[0])
        cohort = [{"source_key": "sharedassets2.assets:2", "room_key": "roomfixture", "path": "Room/Other"}]
        with patch("identities._path_from_root", side_effect=lambda go: ("Room", f"Room/{go.m_Name}")):
            result = extract_local_gameplay(self.ex, self.mapgen, self.colliders, {"custom": []},
                                            residual=cohort)
        self.assertEqual(self.reads, [])
        self.assertEqual(result["excluded"][0]["reason"], "duplicate reviewed direct class")


class LocalSupplementTests(unittest.TestCase):
    def test_exact_cohort_pin_and_duplicate_rejection(self):
        import hashlib
        import json
        entry = {"room_key": "room", "source_key": "fixture:1", "path": "Room/Audio Log"}
        previous = {"complete_runtime": False, "coverage": {"selected": 0, "excluded": 1,
                     "room_identity_sources": 1}, "excluded": [entry]}
        expected = [{**entry, "category": "audio_log"}]
        digest = hashlib.sha256(json.dumps(expected, sort_keys=True, separators=(",", ":"),
                                           ensure_ascii=True).encode()).hexdigest()
        self.assertEqual(local_supplement_cohort(previous, digest), expected)
        with self.assertRaisesRegex(ValueError, "cohort digest mismatch"):
            local_supplement_cohort(previous, "0" * 64)
        previous["excluded"].append(entry)
        previous["coverage"].update(excluded=2, room_identity_sources=2)
        with self.assertRaisesRegex(ValueError, "duplicate prior excluded source"):
            local_supplement_cohort(previous, digest)

    def test_next_cohort_subtracts_only_exact_accepted_owner(self):
        import hashlib
        import json
        old = {"room_key": "room", "source_key": "fixture:1", "path": "Room/Audio Log"}
        new = {"room_key": "room", "source_key": "fixture:2", "path": "Room/Tesla Gate Rework"}
        previous = {"complete_runtime": False, "coverage": {"selected": 0, "excluded": 2,
                    "room_identity_sources": 2}, "excluded": [old, new]}
        accepted = {"complete_runtime": False, "coverage": {"selected": 1, "excluded": 0,
                    "eligible": 1, "room_identity_sources": 2}, "excluded": [],
                    "missing_fields": [], "typetree_failures": {}, "nested": [old]}
        expected = [{**new, "category": "tesla"}]
        digest = hashlib.sha256(json.dumps(expected, sort_keys=True, separators=(",", ":"),
                                           ensure_ascii=True).encode()).hexdigest()
        self.assertEqual(local_supplement_cohort(previous, digest, accepted), expected)
        accepted["nested"] = [{**old, "room_key": "wrong"}]
        with self.assertRaisesRegex(ValueError, "accepted supplement source/owner mismatch"):
            local_supplement_cohort(previous, digest, accepted)

    def test_residual_exact_disjoint_cohort_and_owner_mismatch(self):
        import hashlib
        import json
        rows = [{"source_key": f"fixture:{i}", "room_key": "room", "path": f"Room/{i}"} for i in range(3)]
        previous = {"complete_runtime": False, "coverage": {"selected": 0, "excluded": 3,
                    "room_identity_sources": 3}, "excluded": rows}
        def accepted(row):
            return {"complete_runtime": False, "coverage": {"selected": 1, "excluded": 0,
                     "eligible": 1, "room_identity_sources": 3}, "excluded": [], "missing_fields": [],
                    "typetree_failures": {}, "nested": [row]}
        digest = hashlib.sha256(json.dumps([rows[2]], sort_keys=True, separators=(",", ":"),
                                           ensure_ascii=True).encode()).hexdigest()
        self.assertEqual(local_residual_cohort(previous, accepted(rows[0]), accepted(rows[1]), digest), [rows[2]])
        with self.assertRaisesRegex(ValueError, "accepted residual source/owner mismatch"):
            local_residual_cohort(previous, accepted(rows[0]), accepted(rows[0]), digest)
        with self.assertRaisesRegex(ValueError, "residual cohort digest mismatch"):
            local_residual_cohort(previous, accepted(rows[0]), accepted(rows[1]), "0" * 64)

    def test_snowpile_missing_fields_not_defaulted(self):
        ex = SimpleNamespace(typetree=lambda *_: {"_remainingUses": -1, "_regenerate": 2,
                                                 "_regenerationDuration": float("nan")})
        self.assertEqual(_local_supplement_settings(ex, None, "Snowpile", None),
                         ({}, ["_remainingUses", "_regenerate", "_regenerationDuration"]))

    def test_tesla_only_authored_local_dimensions_and_timing(self):
        from types import SimpleNamespace
        script = LOCAL_NEXT_SUPPLEMENT["tesla"][1]
        tree = {"sizeOfTrigger": 2, "distanceToIdle": 3, "windupTime": 1,
                "cooldownTime": 2, "InactiveTime": 4, "sizeOfKiller": {"x": 1, "y": 2, "z": 3},
                "unrelated": "not exported"}
        ex = SimpleNamespace(typetree=lambda *_: tree)
        settings, gaps = _local_supplement_settings(ex, None, script, None)
        self.assertEqual(gaps, [])
        self.assertEqual(settings["sizeOfKiller"], [1, 2, 3])
        self.assertNotIn("unrelated", settings)
        tree["sizeOfKiller"] = {"x": 1, "y": 2}
        self.assertEqual(_local_supplement_settings(ex, None, script, None)[1], ["sizeOfKiller"])

    def test_only_reviewed_glass_fields_and_missing_values(self):
        glass = LOCAL_SUPPLEMENT["breakable_glass"][1]
        ex = SimpleNamespace(typetree=lambda *_: {"<Health>k__BackingField": 12,
                                                 "_preventScpDamage": 0, "unrelated": "not exported"})
        settings, gaps = _local_supplement_settings(ex, None, glass, None)
        self.assertEqual(settings, {"Health": 12, "_preventScpDamage": False})
        self.assertEqual(gaps, [])
        ex.typetree = lambda *_: {"<Health>k__BackingField": float("nan")}
        self.assertEqual(_local_supplement_settings(ex, None, glass, None),
                         ({}, ["Health", "_preventScpDamage"]))


class LocalDriverTests(unittest.TestCase):
    def setUp(self):
        self.driver = component(LOCAL_DRIVER_PREFIX + "DelegatedDoorDriver")
        self.ex = SimpleNamespace(pptr=lambda reader, ref: SimpleNamespace(deref=lambda: self.driver),
                                  script_name=lambda reader: reader.script,
                                  game_object=lambda reader: SimpleNamespace(m_Name="Child"))
        self.tree = {"_mainDriver": {"m_PathID": 1}, "_group": 19}
        self.script = sorted(LOCAL_ELEVATORS)[0]

    def test_delegated_requires_actual_chamber_without_animator_default(self):
        settings, gaps = _local_door_motion(self.ex, None, self.script, None, self.tree, {})
        self.assertEqual(gaps, ["elevator_chamber"])
        self.assertNotIn("animation", settings)
        settings, gaps = _local_door_motion(self.ex, None, self.script, None, self.tree,
                                             {19: {"asset_id": 1, "door_panels": [{"path": "door", "delta": [1, 0, 0]}]}})
        self.assertEqual(gaps, [])
        self.assertEqual(settings["chamber_motion"], "door_panels")
        self.assertNotIn("animation", settings)
        settings, gaps = _local_door_motion(self.ex, None, self.script, None, self.tree,
                                             {19: {"asset_id": 1, "door_panels": [],
                                                   "gate_b_animation": {"states": [1], "transforms": [1]}}})
        self.assertEqual(gaps, [])
        self.assertEqual(settings["chamber_motion"], "gate_b_animation")
        _, gaps = _local_door_motion(self.ex, None, self.script, None, self.tree,
                                     {19: {"asset_id": 1, "door_panels": []}})
        self.assertEqual(gaps, ["elevator_chamber_motion"])

    def test_roller_and_unknown_remain_gaps(self):
        self.driver.script = LOCAL_DRIVER_PREFIX + "RollerDoorDriver"
        settings, gaps = _local_door_motion(self.ex, None, self.script, None, self.tree, {})
        self.assertEqual(settings["animation_source"], "roller")
        self.assertEqual(gaps, ["roller_motion_solver"])
        self.driver.script = "Unknown"
        self.assertEqual(_local_door_motion(self.ex, None, self.script, None, self.tree, {}),
                         ({}, ["animation_driver"]))

    def test_composite_requires_actual_subdoor_component_join(self):
        tree = {"<SubDoors>k__BackingField": [{"m_PathID": 1}],
                "<SequenceCtrl>k__BackingField": {"<OpenLoopTime>k__BackingField": 1,
                                                   "<WarningTime>k__BackingField": 2}}
        with patch("identities._path_from_root", return_value=("Room", "Room/Child")):
            settings, gaps = _local_door_motion(self.ex, None, LOCAL_CHECKPOINT,
                                                SimpleNamespace(m_Component=[]), tree, {})
        self.assertEqual(gaps, [])
        parent = {"room_key": "owner", "path": "Room/Parent", "source_key": "fixture:1",
                  "components": [{"script": LOCAL_CHECKPOINT, "component_source": "fixture:2",
                                  "settings": settings}]}
        child = {"room_key": "owner", "path": "Room/Child", "source_key": "fixture:3",
                 "components": [{"component_source": "fixture.assets:100", "settings": {"animation": {"clip": 1}}}]}
        self.assertEqual(_local_composite_gaps([parent, child]), [])
        child["room_key"] = "different"
        self.assertEqual(_local_composite_gaps([parent, child])[0]["field"], "composite_subdoor_animation")
        tree["<SubDoors>k__BackingField"] = []
        self.assertEqual(_local_door_motion(self.ex, None, LOCAL_CHECKPOINT,
                                            SimpleNamespace(m_Component=[]), tree, {})[1],
                         ["composite_subdoors_or_sequence"])


class LocalClassifierTests(unittest.TestCase):
    def category(self, native, gameplay=(), containers=(), unknown=None, missing=(), colliders=0):
        return classify_local_headers(native, gameplay, containers, unknown or {}, missing, colliders)[0]

    def test_unknown_mixed_and_missing_override_known(self):
        self.assertEqual(self.category(["MeshRenderer"], unknown={"unreviewed_mono": 1}), "genuinely_unknown")
        self.assertEqual(self.category(["Light"], gameplay=["Snowpile"], unknown={"unreviewed_native": 1}),
                         "genuinely_unknown")
        self.assertEqual(self.category(["Animator"], missing=["Animator"]), "genuinely_unknown")
        self.assertEqual(self.category(["Transform"], gameplay=["Snowpile", "Snowpile"]), "genuinely_unknown")
        self.assertEqual(self.category(["Transform"], gameplay=["Snowpile"]), "requires_ordinary_exporter_support")

    def test_geometry_blocks_decorative_or_no_logic_and_missing_join_stays_unknown(self):
        self.assertEqual(self.category(["Transform", "MeshRenderer"]), "decorative")
        self.assertEqual(self.category(["Transform", "MeshRenderer"], colliders=1), "container_auxiliary")
        self.assertEqual(self.category(["Transform"], colliders=1), "container_auxiliary")
        self.assertEqual(self.category(["Transform", "BoxCollider"]), "genuinely_unknown")
        self.assertEqual(self.category(["Transform"]), "no_standalone_game_logic")
        self.assertEqual(self.category(["Transform"], containers=["MapGeneration.SpawnableRoom"]),
                         "requires_ordinary_exporter_support")

    def test_classifier_cohort_exact_and_deterministic(self):
        import hashlib
        import json
        a = {"source_key": "fixture:1", "room_key": "room", "path": "Room/A",
             "reason": "no reviewed direct ordinary component"}
        b = {**a, "source_key": "fixture:2", "path": "Room/B"}
        residual = {"complete_runtime": False, "coverage": {"selected": 0, "excluded": 2,
                    "examined": 2, "reused": 0, "eligible": 2, "outside_scope": 0, "room_identity_sources": 2},
                    "excluded": [b, a], "nested": [], "reused_mapgen_lockers": []}
        digest = hashlib.sha256(json.dumps([a, b], sort_keys=True, separators=(",", ":"), ensure_ascii=True).encode()).hexdigest()
        self.assertEqual(local_classifier_cohort(residual, digest), [a, b])
        residual["excluded"] = [a, a]
        with self.assertRaisesRegex(ValueError, "duplicate or incomplete classifier source"):
            local_classifier_cohort(residual, digest)

    def test_pb1_path_match_never_invents_native_evidence_or_falls_back_to_geometry_label(self):
        mapgen = {"rooms": {"key": {"prefab": "Room", "identities": [{"source_key": "old:1", "path": "Room/A"}]}}}
        identities = {"nested": [{"root": "Room", "path": "Room/A", "source_key": "old:1", "behaviours": []}]}
        colliders = {"prefabs": {"room:key": [{"identity": "Room/A"}]}}
        prior = _classifier_prior(mapgen, colliders, identities)
        comparison = prior("Room", "Room/A", "new:1")
        self.assertTrue(comparison["source_id_changed"])
        self.assertIsNone(comparison["collider_count"])
        self.assertEqual(comparison["native_direct_headers"], "unavailable from historical saved fixture")
        identities["nested"].append(identities["nested"][0])
        self.assertEqual(_classifier_prior(mapgen, colliders, identities)("Room", "Room/A", "new:1")["semantic_match"],
                         "ambiguous")


if __name__ == "__main__":
    unittest.main()
