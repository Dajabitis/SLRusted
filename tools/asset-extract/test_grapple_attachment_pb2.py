"""Synthetic checks for the narrow PB2 attachment binding extractor."""
import math
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace as NS

sys.path.insert(0, str(Path(__file__).resolve().parent))
from grapple_attachment_pb2 import DIRECT_CURVES, check_bindings, clip_summary, compose_uniform, path_hash


class AttachmentBindingTest(unittest.TestCase):
    def setUp(self):
        self.key = path_hash("AnimatedBone")
        self.paths = {self.key: [("AnimatedBone", ("fixture", 2))]}
        self.ancestors = {("fixture", 1)}

    def test_complete_known_transform_and_scalar_binding(self):
        self.assertEqual(check_bindings([(4, self.key, 2), (95, 0, 7)], self.paths,
                                        self.ancestors, 5), (1, 5))

    def test_animated_ancestor_rejected(self):
        with self.assertRaisesRegex(ValueError, "ancestor"):
            check_bindings([(4, self.key, 1)], self.paths, {("fixture", 2)}, 3)

    def test_missing_and_colliding_binding_rejected(self):
        for paths in ({}, {self.key: [("A", ("fixture", 2)), ("B", ("fixture", 3))]}):
            with self.assertRaisesRegex(ValueError, "ambiguous"):
                check_bindings([(4, self.key, 1)], paths, self.ancestors, 3)

    def test_unclassified_and_count_mismatch_rejected(self):
        for bindings, count in (([(4, self.key, 99)], 1), ([(1, 0, 1)], 1),
                                ([(95, 0, 7)], 2)):
            with self.assertRaises(ValueError):
                check_bindings(bindings, self.paths, self.ancestors, count)

    def test_compose_uniform_rotation_and_scale(self):
        h = math.sqrt(0.5)
        chain = [{"pos": [1, 0, 0], "rot": [0, h, 0, h], "scale": [2, 2, 2]},
                 {"pos": [0, 0, 1], "rot": [0, 0, 0, 1], "scale": [1, 1, 1]}]
        pose = compose_uniform(chain)
        for actual, expected in zip(pose["position"], [3, 0, 0]):
            self.assertAlmostEqual(actual, expected)
        self.assertEqual(pose["scale"], 2)

    def test_bad_chain_rejected(self):
        for q, scale in (([0, 0, 0, 0], [1, 1, 1]), ([0, 0, 0, 1], [1, 2, 1]),
                         ([0, 0, 0, 1], [0, 0, 0]), ([0, 0, 0, 1], [float("nan")] * 3)):
            with self.assertRaises(ValueError):
                compose_uniform([{"pos": [0, 0, 0], "rot": q, "scale": scale}])

    def fixture_clip(self):
        return NS(m_Name="synthetic", m_Legacy=False, m_HasGenericRootTransform=False,
                  m_HasMotionFloatCurves=False, m_Events=[], m_SampleRate=60,
                  object_reader=NS(path_id=42),
                  m_MuscleClip=NS(m_StartTime=0, m_StopTime=1, m_Clip=NS(data=NS(
                      m_StreamedClip=NS(curveCount=2),
                      m_DenseClip=NS(m_CurveCount=1, m_FrameCount=2, m_SampleArray=[0, 1]),
                      m_ConstantClip=NS(data=[0])))),
                  m_ClipBindingConstant=NS(genericBindings=[NS(typeID=4, path=self.key, attribute=2)]),
                  **{name: [] for name in DIRECT_CURVES})

    def test_checked_clip_summary(self):
        result = clip_summary(self.fixture_clip(), self.paths, self.ancestors)
        self.assertEqual(result["compiled_curves"], 4)
        self.assertEqual(result["attachment_transform_curves"], 0)

    def test_clip_motion_direct_events_and_bad_dense_rejected(self):
        for field, value in (("m_HasGenericRootTransform", True), ("m_HasMotionFloatCurves", True),
                             ("m_PositionCurves", [1]), ("m_Events", [1]), ("m_SampleRate", 0)):
            clip = self.fixture_clip()
            setattr(clip, field, value)
            with self.assertRaises(ValueError):
                clip_summary(clip, self.paths, self.ancestors)
        clip = self.fixture_clip()
        clip.m_MuscleClip.m_Clip.data.m_DenseClip.m_SampleArray = []
        with self.assertRaisesRegex(ValueError, "dense"):
            clip_summary(clip, self.paths, self.ancestors)


if __name__ == "__main__":
    unittest.main()
