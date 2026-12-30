"""Resolve every authored attacker clip and prove the PB2 attachment binding.

This exports private model-relative data, not a sampled world animation. The
attachment is constant only when every referenced clip is proven not to animate
it or its ancestors, and automatic Animator root motion is disabled. A future
layout with animated or ambiguous attachment bindings must fail instead.
"""
from __future__ import annotations

import json
import math
import sys
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from grapple_pose_pb2 import AuthoredPose, BUILD, POUNCE, VERSION, ids, verify_source
from chopper import _qmul, _qrotate

FORMAT = "sl-scp953-pb2-attachment-binding-v1"
OUTPUT = "grapple-attachment-pb2-v1.json"
TRANSFORM_WIDTH = {1: 3, 2: 4, 3: 3, 4: 3}
DIRECT_CURVES = (
    "m_PositionCurves", "m_RotationCurves", "m_CompressedRotationCurves",
    "m_EulerCurves", "m_ScaleCurves", "m_FloatCurves", "m_PPtrCurves",
)


def path_hash(path):
    return zlib.crc32(path.encode("utf-8")) & 0xFFFFFFFF


def compose_uniform(chain):
    """Compose local TRS with positive uniform scales; no silent shear approximation."""
    position, rotation, scale = [0.0] * 3, [0.0, 0.0, 0.0, 1.0], 1.0
    for entry in chain:
        p, q, s = entry["pos"], entry["rot"], entry["scale"]
        if (len(p), len(q), len(s)) != (3, 4, 3) or not all(math.isfinite(v) for v in p + q + s):
            raise ValueError("invalid local transform")
        if min(s) <= 0 or max(s) - min(s) > 1e-6:
            raise ValueError("attachment chain requires a positive uniform scale")
        n = math.sqrt(sum(x * x for x in q))
        if abs(n - 1.0) > 1e-5:
            raise ValueError("invalid local rotation")
        delta = _qrotate(rotation, [scale * v for v in p])
        position = [a + b for a, b in zip(position, delta)]
        rotation = _qmul(rotation, [x / n for x in q])
        scale *= s[0]
    if not all(math.isfinite(v) for v in position + rotation + [scale]):
        raise ValueError("invalid composed transform")
    return {"position": position, "rotation": rotation, "scale": scale}


def check_bindings(bindings, paths, ancestors, compiled_count):
    """Strictly resolve all Transform bindings; reject moving ancestors/unknown curves."""
    count, bound = 0, set()
    for kind, path, attribute in bindings:
        if kind == 4:
            if attribute not in TRANSFORM_WIDTH:
                raise ValueError("unsupported Transform binding attribute")
            candidates = paths.get(path, [])
            if len(candidates) != 1:
                raise ValueError("unresolved or ambiguous Transform path")
            if candidates[0][1] in ancestors:
                raise ValueError("attachment or ancestor has an animation curve")
            bound.add(path)
            count += TRANSFORM_WIDTH[attribute]
        elif kind == 95 and path == 0:
            # Animator scalar channels are not local Transform curves. Root
            # motion flags are checked independently for the Animator and clip.
            count += 1
        else:
            raise ValueError("unclassified animation binding")
    if count != compiled_count:
        raise ValueError(f"compiled curve count does not match bindings: {count} != {compiled_count}")
    return len(bound), count


def clip_summary(clip, paths, ancestors):
    if clip.m_Legacy or clip.m_HasGenericRootTransform or clip.m_HasMotionFloatCurves:
        raise ValueError(f"{clip.m_Name}: unsupported clip root motion")
    if any(getattr(clip, name) for name in DIRECT_CURVES) or clip.m_Events:
        raise ValueError(f"{clip.m_Name}: direct curves or animation events require further analysis")
    muscle = clip.m_MuscleClip
    data = muscle.m_Clip.data
    streamed, dense, constant = data.m_StreamedClip, data.m_DenseClip, data.m_ConstantClip
    if dense.m_CurveCount * dense.m_FrameCount != len(dense.m_SampleArray):
        raise ValueError("invalid dense curve dimensions")
    count = streamed.curveCount + dense.m_CurveCount + len(constant.data)
    bindings = [(b.typeID, b.path, b.attribute) for b in clip.m_ClipBindingConstant.genericBindings]
    bound, count = check_bindings(bindings, paths, ancestors, count)
    start, stop, rate = muscle.m_StartTime, muscle.m_StopTime, clip.m_SampleRate
    if not all(math.isfinite(v) for v in (start, stop, rate)) or stop < start or rate <= 0:
        raise ValueError("bad clip timing")
    return {"name": clip.m_Name, "id": clip.object_reader.path_id, "start": start,
            "stop": stop, "sample_rate": rate, "resolved_transform_paths": bound,
            "compiled_curves": count, "attachment_transform_curves": 0}


def extract(data):
    hashes = verify_source(data)
    a = AuthoredPose(data)
    pounces = []
    for obj in a.origin.objects.values():
        if obj.type.name == "MonoBehaviour" and a.ex.script_name(obj) == POUNCE:
            tree = obj.read_typetree(check_read=True)
            if tree["<RootAttachmentPoint>k__BackingField"]["m_PathID"]:
                pounces.append((obj, tree))
    if len(pounces) != 1:
        raise ValueError("expected one authored grapple attachment")
    obj, tree = pounces[0]
    target = a.point(obj, tree, "RootAttachmentPoint")
    chain = a.hierarchy(target)
    owner = a.hierarchy(a.owner(obj, tree))
    if ids(owner) != ids(chain)[:-1]:
        raise ValueError("attachment must be a child of its Pounce component owner")
    root = a.origin.objects[chain[0]["id"]].read()
    # Resolve all hierarchy paths against actual parent/child links. Hash
    # collisions are kept as separate entries and rejected on any bound path.
    paths, seen, animators = {}, set(), []
    stack = [(root, "")]
    while stack:
        node, path = stack.pop()
        ident = a.key(node.object_reader)
        if ident in seen:
            raise ValueError("cyclic or duplicate model hierarchy")
        seen.add(ident)
        paths.setdefault(path_hash(path), []).append((path, ident))
        go = a.reader(node.m_GameObject, "GameObject").read()
        for ref in go.m_Components:
            component = a.reader(ref)
            if component.type.name == "Animator":
                animators.append((node, component))
        for ref in node.m_Children:
            child = a.reader(ref, "Transform").read()
            if a.key(a.reader(child.m_Father, "Transform")) != ident:
                raise ValueError("model child has a different parent")
            name = a.reader(child.m_GameObject, "GameObject").read().m_Name
            stack.append((child, f"{path}/{name}" if path else name))
    if len(animators) != 1 or a.key(animators[0][0].object_reader) != a.key(root.object_reader):
        raise ValueError("expected one model-root Animator")
    animator = animators[0][1]
    values = animator.read_typetree(check_read=True)
    if values["m_ApplyRootMotion"] or not values["m_HasTransformHierarchy"]:
        raise ValueError("Animator applies root motion or lacks an authored hierarchy")
    if a.key(a.owner(animator, values).object_reader) != a.key(root.object_reader):
        raise ValueError("Animator owner mismatch")
    controller = a.resolved(animator, values["m_Controller"], "AnimatorController")
    references = controller.read_typetree(check_read=True)["m_AnimationClips"]
    if not references:
        raise ValueError("controller has no clips")
    clips = {}
    ancestors = set(ids(chain))
    if not ancestors <= seen:
        raise ValueError("attachment path is not inside the Animator hierarchy")
    for ref in references:
        clip = a.resolved(controller, ref, "AnimationClip")
        ident = a.key(clip)
        if ident not in clips:
            clips[ident] = clip_summary(clip.read(), paths, ancestors)
    return {"format": FORMAT, "version": VERSION, "build": BUILD, "source_sha256": hashes,
            "scope": "serialized-model-relative-binding-only", "animator": list(a.key(animator)),
            "controller": list(a.key(controller)), "automatic_root_motion": False,
            "model_tree_transforms": len(seen), "model_root_bind": chain[0],
            "attachment_chain": chain[1:], "model_relative_pose": compose_uniform(chain[1:]),
            "constant_in_all_controller_clips": True,
            "world_motion_requires_model_transform": True,
            "controller_clip_references": len(references),
            "clips": [clips[key] for key in sorted(clips)]}


def write_attachment(data, output):
    if output.name != OUTPUT or output.exists():
        raise ValueError(f"choose a fresh {OUTPUT} destination")
    result = extract(data)
    with output.open("x", encoding="utf-8") as file:
        file.write(json.dumps(result, indent=1, allow_nan=False) + "\n")
    print(f"{OUTPUT}: {len(result['clips'])} unique clips, attachment binding constant across all")


if __name__ == "__main__":
    write_attachment(*map(Path, sys.argv[1:]))
