"""Regression cases for empty collision assets and dedicated flight sampling."""
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace as Obj
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import colliders
from ntf_motion import _curve, _spline


class DeploymentAssets(unittest.TestCase):
    def test_empty_mesh_is_distinct_from_failed_decode(self):
        collector = colliders._Collector(None)
        mesh = Obj(m_Name="empty", m_VertexData=Obj(m_VertexCount=0), m_IndexBuffer=[],
                   m_BakedTriangleCollisionMesh=[], m_BakedConvexCollisionMesh=[],
                   m_CompressedMesh=Obj(m_Vertices=Obj(m_NumItems=0)), m_SubMeshes=[])
        reader = Obj(assets_file=Obj(name="fixture"), path_id=1, read=lambda: mesh)
        collider = Obj(m_Mesh=Obj(m_PathID=1, deref=lambda: reader), m_GameObject=Obj(m_PathID=2))
        with patch.object(colliders, "MeshHandler", side_effect=ValueError("broken mesh")):
            self.assertIsNone(collector.mesh(collider))
            self.assertEqual(len(collector.empty_meshes), 1)
            self.assertEqual(collector.failures, 0)
            mesh.m_BakedTriangleCollisionMesh = [1]
            self.assertIsNone(collector.mesh(collider))
            self.assertEqual(len(collector.empty_meshes), 1)
            self.assertEqual(collector.failures, 1)

    def test_linear_path_and_eased_progress(self):
        self.assertEqual(list(_spline([[-2], [0], [2], [4]], .25)), [(.5, 2., 0.)])
        keys = [dict(time=0., value=0., outSlope=0., weightedMode=0),
                dict(time=1., value=1., inSlope=0., weightedMode=0)]
        self.assertEqual(_curve(keys, .25), .15625)
        self.assertEqual(_curve(keys, 2.), 1.)


if __name__ == "__main__":
    unittest.main()
