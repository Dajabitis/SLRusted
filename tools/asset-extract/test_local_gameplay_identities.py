"""Synthetic local projection checks; no game files are loaded."""
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from identities import LOCAL_LIGHT, SCRIPT_IDENTITY, extract_local_gameplay


def component(script, tree=None):
    return SimpleNamespace(type=SimpleNamespace(name="MonoBehaviour"), script=script, tree=tree)


def room_row(path_id, label):
    return {"source_key": f"sharedassets2.assets:{path_id}", "path": f"Room/{label}",
            "object": label, "local_position": [0, 0, 0], "local_rotation": [0, 0, 0, 1],
            "local_scale": [1, 1, 1], "active": True, "active_self": True}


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
            return extract_local_gameplay(self.ex, self.mapgen, self.colliders)

    def test_selected_only_and_exact_owner(self):
        result = self.project()
        self.assertFalse(result["complete_runtime"])
        self.assertEqual(result["coverage"]["room_identity_sources"], 2)
        self.assertEqual(result["coverage"]["selected"], 1)
        self.assertEqual(result["coverage"]["excluded"], 1)
        self.assertEqual(result["nested"][0]["components"],
                         [{"script": LOCAL_LIGHT, "settings": {"<PreventBlackouts>k__BackingField": True}}])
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


if __name__ == "__main__":
    unittest.main()
