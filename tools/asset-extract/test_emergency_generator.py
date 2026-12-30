import math
import unittest
from types import SimpleNamespace
from emergency_generator import FIELDS, SCRIPT, apply_settings, collider_proofs, extract_emergency_generator_settings, settings_from_tree


def tree():
    return dict.fromkeys(FIELDS, 1)


def colliders(owner):
    return [{"path": owner + "/Door", "collider_id": 0, "point": [0, 0, 0],
             "target": {"script": SCRIPT, "object": owner, "same_identity_root": True}},
            {"path": owner + "/Switch", "collider_id": 1, "point": [0, 0, 1],
             "target": {"script": SCRIPT, "object": owner, "same_identity_root": True}}]


def reader(ex, owner):
    return colliders(owner.m_Name)

class FakeExtractor:
    def __init__(self, rows):
        self.rows = rows
    def load(self, *files):
        return files
    def monobehaviours(self, env, wanted):
        assert wanted == {SCRIPT}
        yield from self.rows
    def typetree(self, obj, script):
        return obj.fields
    def game_object(self, obj):
        return SimpleNamespace(m_Name=obj.name)


class EmergencyGeneratorTest(unittest.TestCase):
    def test_explicit_fields_only(self):
        value = tree()
        value["unrelated"] = "excluded"
        self.assertEqual(set(settings_from_tree(value)), set(FIELDS))

    def test_missing_and_invalid_are_rejected(self):
        value = tree()
        del value[FIELDS[-1]]
        with self.assertRaisesRegex(ValueError, "Missing"):
            settings_from_tree(value)
        for bad in (math.nan, math.inf, -1, True):
            value = tree()
            value[FIELDS[-1]] = bad
            with self.assertRaisesRegex(ValueError, "Invalid"):
                settings_from_tree(value)

    def test_deterministic_order_and_scope(self):
        def row(file, path, owner):
            return SimpleNamespace(name=file), SimpleNamespace(path_id=path, name=owner, fields=tree()), SCRIPT
        result = extract_emergency_generator_settings(FakeExtractor([row("b", 2, "B"), row("a", 1, "A")]), ["b", "a"], reader)
        self.assertEqual([x["object"] for x in result["generators"]], ["A", "B"])
        self.assertFalse(result["complete_runtime"])

    def test_duplicate_and_empty_are_rejected(self):
        with self.assertRaisesRegex(ValueError, "No authored"):
            extract_emergency_generator_settings(FakeExtractor([]), ["a"], reader)
        row = (SimpleNamespace(name="a"), SimpleNamespace(path_id=1, name="A", fields=tree()), SCRIPT)
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            extract_emergency_generator_settings(FakeExtractor([row, row]), ["a"], reader)



    def test_apply_only_object_settings_preserves_original(self):
        target = {
            "file": "a", "object": "Generator",
            "colliders": colliders("Generator"),
            "behaviours": [{"script": SCRIPT, "path": "Generator", "settings": {},
                            "unrelated": "unchanged"}],
        }
        for c in target["colliders"]: c["target"].pop("same_identity_root")
        identities = {"scene": [], "prefabs": [target], "nested": []}
        projection = {"scope": SCRIPT, "complete_runtime": False, "generators": [
            {"file": "a", "object": "Generator", "settings": tree(), "colliders": collider_proofs(colliders("Generator"), "Generator")}]}
        result, matched = apply_settings(identities, projection)
        self.assertEqual(matched, 1)
        self.assertEqual(target["behaviours"][0]["settings"], {})
        self.assertEqual(result["prefabs"][0]["behaviours"][0]["settings"], tree())
        self.assertEqual(result["prefabs"][0]["behaviours"][0]["unrelated"], "unchanged")
        self.assertTrue(all(c["target"]["same_identity_root"] for c in result["prefabs"][0]["colliders"]))
        self.assertTrue(all("same_identity_root" not in c["target"] for c in target["colliders"]))

    def test_apply_rejects_missing_owner_and_conflict(self):
        target = {"file": "a", "object": "Generator", "colliders": colliders("Generator"), "behaviours": [
            {"script": SCRIPT, "path": "Generator", "settings": {FIELDS[-1]: 3}}]}
        identities = {"scene": [], "prefabs": [target], "nested": []}
        row = {"file": "a", "object": "Generator", "settings": tree(), "colliders": collider_proofs(colliders("Generator"), "Generator")}
        projection = {"scope": SCRIPT, "complete_runtime": False, "generators": [row]}
        with self.assertRaisesRegex(ValueError, "conflicts"):
            apply_settings(identities, projection)
        projection["generators"] = []
        with self.assertRaisesRegex(ValueError, "no exact"):
            apply_settings(identities, projection)

if __name__ == "__main__":
    unittest.main()
