"""Extract Gate B animator evidence to stdout; do not copy the output into Git."""

import json
import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from chopper import _binding_curves, _streamed_frames
from door_anim import _crc_path
from identities import _transform

SCRIPT = "Interactables.Interobjects.DiagonalCargoElevatorChamber"
PREFAB = "DiagonalCargoElevator_GateB"
PATHS = ("Trim_Elevator_GateB/Platform", "Trim_Elevator_GateB/Platform/Safety Rotation Axis")


def probe_extractor(ex):
    env = ex.load("resources.assets")
    found = [(obj, ex.game_object(obj)) for _, obj, _ in ex.monobehaviours(env, {SCRIPT})
             if ex.game_object(obj) is not None and ex.game_object(obj).m_Name == PREFAB]
    if len(found) != 1:
        raise ValueError(f"expected one Gate B prefab, found {len(found)}")
    owner, root = found[0]
    source = ex.typetree(owner, SCRIPT)
    animator = ex.pptr(owner, source["_sequenceAnimator"]).deref()
    anim_go = animator.read().m_GameObject.read()
    controller = animator.read().m_Controller.deref()
    tree = controller.read_typetree()
    names = dict(tree["m_TOS"])
    machines = tree["m_Controller"]["m_StateMachineArray"]
    layer = tree["m_Controller"]["m_LayerArray"][0]["data"]
    sm = machines[layer["m_StateMachineIndex"]]["data"]
    states = [item["data"] for item in sm["m_StateConstantArray"]]

    def transition(item):
        t = item["data"]
        return {"destination": names[states[t["m_DestinationState"]]["m_NameID"]],
                "duration": t["m_TransitionDuration"], "fixed": t["m_HasFixedDuration"],
                "exit": t["m_ExitTime"] if t["m_HasExitTime"] else None,
                "self": t["m_CanTransitionToSelf"],
                "conditions": [{"parameter": names[c["data"]["m_EventID"]],
                                "mode": c["data"]["m_ConditionMode"],
                                "threshold": c["data"]["m_EventThreshold"]}
                               for c in t["m_ConditionConstantArray"]]}

    state_rows = []
    for state in states:
        node = state["m_BlendTreeConstantArray"][0]["data"]["m_NodeArray"][0]["data"]
        clip = ex.pptr(controller, tree["m_AnimationClips"][node["m_ClipID"]]).deref().read()
        bindings = _binding_curves(clip)
        selected = {i: (_crc_path(b.path, anim_go), b.attribute, b.typeID)
                    for i, b in bindings.items() if b.path}
        selected = {i: v for i, v in selected.items() if v[0] in PATHS}
        if len(selected) != 6 or any(v[1:] != (4, 4) for v in selected.values()):
            raise ValueError(f"unexpected Gate B transform bindings in {clip.m_Name}")
        data = clip.m_MuscleClip.m_Clip.data
        if data.m_DenseClip.m_CurveCount:
            raise ValueError(f"unsupported dense curves in {clip.m_Name}")
        frames = [{"time": t, "keys": [{"index": i, "coefficients": coeff}
                                        for i, coeff in keys if i in selected]}
                  for t, keys in _streamed_frames(clip) if math.isfinite(t) and t >= 0]
        frames = [f for f in frames if f["keys"]]
        const_start = data.m_StreamedClip.curveCount
        constants = {i: data.m_ConstantClip.data[i - const_start]
                     for i in selected if const_start <= i < const_start + len(data.m_ConstantClip.data)}
        state_rows.append({"name": names[state["m_NameID"]], "clip": clip.m_Name,
                           "duration": clip.m_MuscleClip.m_StopTime, "speed": state["m_Speed"],
                           "loop": state["m_Loop"], "bindings": selected, "constants": constants,
                           "frames": frames, "transitions": [transition(t) for t in state["m_TransitionConstantArray"]]})

    transforms = []
    def walk(go, path):
        t = _transform(go)
        if t is None:
            return
        name = f"{path}/{go.m_Name}" if path else go.m_Name
        if name.endswith(("/Platform", "/Safety Rotation Axis", "/Bridge_safety")):
            transforms.append({"path": name, "position": [t.m_LocalPosition.x, t.m_LocalPosition.y, t.m_LocalPosition.z],
                               "rotation": [t.m_LocalRotation.x, t.m_LocalRotation.y, t.m_LocalRotation.z, t.m_LocalRotation.w],
                               "scale": [t.m_LocalScale.x, t.m_LocalScale.y, t.m_LocalScale.z]})
        for child in t.m_Children:
            walk(child.read().m_GameObject.read(), name)
    walk(root, "")
    return {"controller": controller.read().m_Name, "animator_enabled": bool(animator.read().m_Enabled),
            "ticks_while_active": source["_animatorTicksWhileActive"],
            "default": names[states[sm["m_DefaultState"]]["m_NameID"]],
            "transforms": transforms, "states": state_rows,
            "any_state": [transition(t) for t in sm["m_AnyStateTransitionConstantArray"]]}


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("usage: python -I pb1_gate_b_anim_probe.py <Dedicated SCPSL_Data>")
    from extract import Extractor

    print(json.dumps(probe_extractor(Extractor(Path(sys.argv[1]))), indent=2, allow_nan=False))
