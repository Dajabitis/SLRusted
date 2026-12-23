from types import SimpleNamespace as NS
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from ordinary_world46 import AssetHeaders, IDENTITY, ROOM_ASSET, BUILD, VERSION, cohort, digest, flag, geometry, read_pinned, refine, refinement_roles, approved_parent


def ptr(i):
    return NS(m_FileID=0, m_PathID=i)


def component(i, kind, value):
    return NS(path_id=i, type=NS(name=kind), read=lambda: value)


def vector(*v):
    return NS(**dict(zip("xyzw", v)))


class OrdinaryWorldTests(unittest.TestCase):
    def setUp(self):
        self.ref = {"source_key": "sharedassets2.assets:3", "room_key": "room:1",
                    "root": "Panel", "path": "Panel", "category": "genuinely_unknown",
                    "active_self": True, "known_native_counts": {"Transform": 1},
                    "known_gameplay_headers": [], "known_container_headers": [],
                    "unknown_counts": {"unreviewed_mono": 2}}
        self.m = {"source_key": self.ref["source_key"], "object": "Panel", "path": "Panel", "active": True}
        self.room = {"prefab": "Panel", "identities": [self.m]}
        self.ledger = {"rows": [dict(self.ref, category="unknown_direct_logic")]}

    def sources(self):
        return list(cohort(self.ledger, {"rows": [self.ref]}, {"room:1": self.room}))

    def test_exact_join_rejects_repeated_identity_even_same_name(self):
        self.assertEqual(self.sources()[0][0], self.ref["source_key"])
        self.room["identities"].append(self.m.copy())
        with self.assertRaisesRegex(ValueError, "exactly one"):
            self.sources()

    def test_exact_join_rejects_wrong_owner_and_path(self):
        self.room["prefab"] = "Another"
        with self.assertRaisesRegex(ValueError, "owner/path"):
            self.sources()
        self.room["prefab"] = "Panel"
        self.m["path"] = "Panel/Another"
        with self.assertRaisesRegex(ValueError, "owner/path"):
            self.sources()

    def test_missing_source_or_duplicate_cohort_is_not_completion(self):
        self.ledger["rows"].append(self.ledger["rows"][0])
        with self.assertRaisesRegex(ValueError, "duplicate source"):
            self.sources()
        self.ledger["rows"] = []
        with self.assertRaisesRegex(ValueError, "cohort"):
            self.sources()

    def test_native_shapes_are_not_normalized_or_defaulted(self):
        v = NS(m_Center=vector(1, 2, 3), m_Size=vector(0, 0.6, 8), m_Enabled=1, m_IsTrigger=False)
        self.assertEqual(geometry("BoxCollider", v),
                         {"center": [1,2,3], "size": [0,.6,8], "enabled": True,"is_trigger": False})
        v.m_Radius = float("nan")
        with self.assertRaisesRegex(ValueError, "sphere radius"):
            geometry("SphereCollider", v)
        v.m_Size = vector(-1, 0, 1)
        with self.assertRaisesRegex(ValueError, "box extent"):
            geometry("BoxCollider", v)
        for invalid in ("yes", 2, 1.0, None):
            with self.assertRaisesRegex(ValueError, "bool"):
                flag(invalid)

    def test_unknown_script_is_redacted_but_still_counted_and_not_read(self):
        go = NS(m_Name="Panel", m_IsActive=True, m_Component=[NS(component=ptr(i)) for i in [2,3,4,5]])
        t = NS(m_GameObject=ptr(1), m_Father=ptr(0), m_LocalPosition=vector(1,2,3), m_LocalRotation=vector(0,0,0,1),
               m_LocalScale=vector(1,1,1))
        objects = {1: component(1,"GameObject",go), 2: component(2,"Transform",t)}
        for i in (3,4,5):
            objects[i] = NS(path_id=i, type=NS(name="MonoBehaviour"),
                            read=lambda: self.fail("unexpected script payload read"))
        headers = AssetHeaders(NS(objects=objects), None)
        names = {3:IDENTITY,4:"PocketDimensionTeleport",5:"NotAnAllowedClass"}
        def head(obj):
            return NS(m_Enabled=1, m_GameObject=ptr(1)),names[obj.path_id]
        with patch.object(headers,"script",side_effect=head):
            r = headers.project(ROOM_ASSET+":3",self.ref,self.m)
            self.assertEqual(r["direct_roles"], ["PocketDimensionTeleport"])
            self.assertEqual(r["unreviewed_mono_count"],1)
            self.assertNotIn(names[5],json.dumps(r))
            self.assertEqual([x["ordinal"] for x in r["components"]],[0,2])
            self.ref["unknown_counts"]={"unreviewed_mono":1}
            with self.assertRaisesRegex(ValueError,"coverage"):
                headers.project(ROOM_ASSET+":3",self.ref,self.m)

    def test_nonlocal_component_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "nonlocal"):
            AssetHeaders(NS(objects={}),None).local(NS(m_FileID=1,m_PathID=1))

    def test_local_component_owned_by_other_valid_go_is_rejected(self):
        go = NS(m_Name="Panel", m_IsActive=True, m_Component=[NS(component=ptr(i)) for i in [2,3,4]])
        tr = NS(m_GameObject=ptr(1), m_Father=ptr(0))
        objs = {1: component(1,"GameObject",go), 2: component(2,"Transform",tr),
                3: component(3,"MonoBehaviour",None), 4: component(4,"MonoBehaviour",None),
                6: component(6,"GameObject",NS(m_Name="Other"))}
        reader = AssetHeaders(NS(objects=objs),None)
        def head(obj):
            return (NS(m_GameObject=ptr(1 if obj.path_id == 3 else 6),m_Enabled=1),
                    IDENTITY if obj.path_id == 3 else "Interactables.Interobjects.EmergencyDoorRelease")
        with patch.object(reader,"script",side_effect=head):
            with self.assertRaisesRegex(ValueError,"wrong component owner"):
                reader.project(ROOM_ASSET+":3",self.ref,self.m)

    def test_refine_reads_only_unresolved_interaction_surfaces(self):
        source=self.ref["source_key"]
        old={"source_key":source,"prefab":"Panel","path":"Panel","room_key":"room:1",
             "direct_roles":["Interactables.InteractableCollider"], "unreviewed_mono_count":1,
             "components":[{"source_key":"file:7"}]}
        prev={"build":BUILD,"version":VERSION,"complete_runtime":False,
              "format":"ordinary-world46-v1","rows":[old]}
        role="Interactables.Interobjects.EmergencyDoorRelease"
        new=dict(old,direct_roles=old["direct_roles"]+[role],unreviewed_mono_count=0,
                 components=old["components"]+[{"source_key":"file:8","type":role}])
        reader=NS(project=lambda *_:new)
        self.assertEqual(refine(reader,self.sources(),prev),([new],1))
        new["components"][0]={"source_key":"file:7","changed":True}
        with self.assertRaisesRegex(ValueError,"prior component changed"):
            refine(reader,self.sources(),prev)
        unrelated=dict(old,direct_roles=[])
        self.assertEqual(refine(None,self.sources(),dict(prev,rows=[unrelated])),([unrelated],0))

    def test_shelter_refinement_requires_exact_source_and_owner(self):
        old = {"source_key":"sharedassets2.assets:413480", "prefab":"EZ_Shelter",
               "path":"EZ_Shelter/Mice","unreviewed_mono_count":1,"direct_roles":[]}
        self.assertEqual(refinement_roles(old), {"SqueakSpawner"})
        for key in ("source_key","prefab","path"):
            self.assertEqual(refinement_roles(dict(old, **{key:"other"})), set())
        self.assertEqual(refinement_roles(dict(old, unreviewed_mono_count=0)), set())

    def test_refinement_rejects_an_unpinned_parent(self):
        with tempfile.TemporaryDirectory() as td:
            p = Path(td)/"test.json"
            p.write_text('{"format":"ordinary-world46-v2"}',encoding="utf-8")
            with self.assertRaisesRegex(ValueError,"unverified refinement parent"):
                approved_parent(p)

    def test_changed_input_fails_before_parse(self):
        with tempfile.TemporaryDirectory() as td:
            p=Path(td)/"test.json"
            p.write_text("{}",encoding="utf-8")
            pin=digest(p)
            self.assertEqual(read_pinned(p,pin),{})
            p.write_text("untrusted",encoding="utf-8")
            with self.assertRaisesRegex(ValueError,"changed"):
                read_pinned(p,pin)


if __name__ == "__main__":
    unittest.main()
