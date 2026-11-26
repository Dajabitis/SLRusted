"""Door animation settings for the server's door collision simulation.

`BasicDoor` drives its panels with an Animator whose `isOpen` bool selects the open or closed
state; `DoorVariant.Update` keeps the colliders solid while opening and turns them into triggers
while closing until `AnticheatPassageApproved` stops approving passage. The server reproduces
that with the animation's timing and the panels' travel:

  * the open/closed state durations come from the AnimatorController's state machine
    (`m_Clip` length / |`m_Speed`| plus the transition's fixed duration);
  * each animated panel's travel comes from the clip's `m_ValueArrayDelta` (start/stop local
    positions) matched to hierarchy paths by CRC32 (`genericBindings`), expressed in the
    identity root's space so the collision world can offset the panel's colliders;
  * `_stateMoveable`/`_stateStator` rest positions and `_stateMinDis`/`_stateMaxDis` give
    `GetExactState`.

The clips' exact curves live in the compressed `m_StreamedClip`, which this extractor does not
decode: the server interpolates linearly between the confirmed start and stop poses. That is an
approximation of the original curve shape, not a copy of it; the endpoints and timings are exact.
"""

from __future__ import annotations

import zlib

from identities import _transform, _trs, _mul


def _crc(path: str) -> int:
    return zlib.crc32(path.encode("utf-8")) & 0xFFFFFFFF


# Curves per binding, by Unity's `EditorCurveBinding` attribute: m_LocalPosition (3),
# m_LocalRotation quaternion (4), m_LocalScale (3), localEulerAnglesRaw (3), anything else (1).
# `m_MuscleClip.m_ValueArrayDelta` holds one start/stop pair per *curve*, in binding order, so a
# binding's first value is the running sum of the previous bindings' curve counts - not `i * 3`.
_CURVES_PER_ATTRIBUTE = {1: 3, 2: 4, 3: 3, 4: 3}


def _curve_start(tree: dict) -> dict[int, int]:
    """The first `m_ValueArrayDelta` index of every generic binding, by binding index."""
    bindings = tree.get("m_ClipBindingConstant", {}).get("genericBindings", [])
    starts = {}
    curve = 0
    for i, binding in enumerate(bindings):
        starts[i] = curve
        curve += _CURVES_PER_ATTRIBUTE.get(binding.get("attribute"), 1)
    return starts


def _pose_relative(go, root_go):
    """The GameObject's 4x4 pose in the identity root's space (Gauss-Jordan inverse of the root
    pose, so scaled/rotated ancestors are handled)."""
    def pose(x):
        t = _transform(x)
        m = _trs(t)
        if t.m_Father.m_PathID:
            m = _mul(pose(t.m_Father.read().m_GameObject.read()), m)
        return m

    base = pose(root_go)
    target = pose(go)
    aug = [list(row) + [float(i == j) for j in range(4)] for i, row in enumerate(base)]
    for col in range(4):
        piv = max(range(col, 4), key=lambda r: abs(aug[r][col]))
        aug[col], aug[piv] = aug[piv], aug[col]
        d = aug[col][col]
        if abs(d) < 1e-12:
            return None
        aug[col] = [v / d for v in aug[col]]
        for r in range(4):
            if r != col:
                f = aug[r][col]
                aug[r] = [a - f * b for a, b in zip(aug[r], aug[col])]
    inv = [row[4:] for row in aug]
    return _mul(inv, target)


def _path_to(go, stop_go) -> str | None:
    """Hierarchy path from `stop_go` (exclusive) down to `go`, or None outside it."""
    stop_id = stop_go.object_reader.path_id if stop_go is not None else None
    names = []
    cur = go
    while cur is not None:
        if stop_id is not None and cur.object_reader.path_id == stop_id:
            return "/".join(reversed(names))
        names.append(cur.m_Name)
        t = _transform(cur)
        if t is None or not t.m_Father.m_PathID:
            return None
        cur = t.m_Father.read().m_GameObject.read()
    return None


def _panels(ex, owner, clip_reader, anim_go, root_go) -> list[dict]:
    """The clip's animated position bindings as panels: hierarchy path from the identity root
    and the closed -> open translation delta in the identity root's space. The clip is read in
    its forward direction (start -> stop); callers pass the clip that plays closed -> open."""
    tree = clip_reader.read_typetree()
    binds = tree.get("m_ClipBindingConstant", {}).get("genericBindings", [])
    deltas = tree.get("m_MuscleClip", {}).get("m_ValueArrayDelta", [])
    starts = _curve_start(tree)
    panels = []
    for i, b in enumerate(binds):
        # attribute 1 = m_LocalPosition, typeID 4 = Transform, customType 0 (not euler).
        if b.get("attribute") != 1 or b.get("typeID") != 4 or b.get("customType") != 0:
            continue
        first = starts.get(i, 0)
        if first + 2 >= len(deltas):
            continue
        delta = [deltas[first + k]["m_Stop"] - deltas[first + k]["m_Start"] for k in range(3)]
        if all(abs(v) < 1e-6 for v in delta):
            continue
        # Find the GameObject whose path from the animator hashes to the binding.
        match = None

        def walk(go, path):
            nonlocal match
            if match is not None:
                return
            t = _transform(go)
            if t is None:
                return
            for child_ptr in t.m_Children:
                child = child_ptr.read()
                child_go = child.m_GameObject.read()
                child_path = f"{path}/{child_go.m_Name}" if path else child_go.m_Name
                if _crc(child_path) == b["path"]:
                    match = child_go
                    return
                walk(child_go, child_path)

        walk(anim_go, "")
        if match is None:
            continue
        full_path = _path_to(match, root_go)
        if full_path is None:
            continue
        # The Animator writes the transform's localPosition; the world displacement is the
        # parent chain's linear part times the local delta. Express it in the identity root's
        # space (the collision world places colliders relative to that root).
        t = _transform(match)
        parent_go = t.m_Father.read().m_GameObject.read() if t.m_Father.m_PathID else root_go
        parent_rel = _pose_relative(parent_go, root_go)
        if parent_rel is None:
            continue
        root_delta = [sum(parent_rel[r][k] * delta[k] for k in range(3)) for r in range(3)]
        panels.append({"path": full_path, "delta": root_delta})
    return panels


def _state_panels(ex, owner, tree, root_go, panels) -> dict | None:
    """`GetExactState`'s moveable/stator rest positions (identity-root space), the distance range,
    and which panel drives the moveable (its displacement per unit progress)."""
    out = {}
    rests = {}
    for key, field in (("moveable", "_stateMoveable"), ("stator", "_stateStator")):
        ref = tree.get(field) or {}
        if not ref.get("m_PathID"):
            return None
        try:
            tr = ex.pptr(owner, ref).deref().read()
            go = tr.m_GameObject.read()
            path = _path_to(go, root_go)
            rel = _pose_relative(go, root_go)
        except Exception:  # noqa: BLE001 - missing transforms are reported as absent
            return None
        if path is None or rel is None:
            return None
        out[key] = path
        rests[key] = [rel[i][3] for i in range(3)]
    out["moveable_rest"] = rests["moveable"]
    out["stator_rest"] = rests["stator"]
    out["min_dis"] = float(tree.get("_stateMinDis", 0.0))
    out["max_dis"] = float(tree.get("_stateMaxDis", 0.0))
    # The moveable rides every animated ancestor (and itself): its displacement per unit
    # progress is the sum of their root-space deltas (translations compose additively).
    drive = [0.0, 0.0, 0.0]
    for p in panels:
        if out["moveable"] == p["path"] or out["moveable"].startswith(p["path"] + "/"):
            drive = [drive[k] + p["delta"][k] for k in range(3)]
    out["drive_delta"] = drive
    return out


def blast_door_animation(ex, owner, go, root_go) -> dict | None:
    """`BlastDoor`'s animation: the `IsOpen` bool flips between a clip that holds the open pose
    and a clip that slides the two leaves shut.

    Unlike `BasicDoor` there is no `GetExactState`; the object only drives an Animator. The open
    state's clip holds the leaves apart (constant keys), the closing clip runs from that pose to
    the authored one. `close_time` is the closing clip's length; the opening transition is
    normalized to the closed state's length, which is the same clip, so both directions take it.
    """
    anim = None
    for comp in go.m_Component:
        component = comp.component.deref()
        if component.type.name == "Animator":
            anim = component
            break
    if anim is None:
        return None
    try:
        anim_tree = anim.read_typetree()
        ctrl_ref = anim_tree.get("m_Controller") or {}
        if not ctrl_ref.get("m_PathID"):
            return None
        ctrl = ex.pptr(anim, ctrl_ref).deref()
        ct = ctrl.read_typetree()
        anim_go = anim.read().m_GameObject.read()
    except Exception:  # noqa: BLE001 - objects without a readable controller are skipped
        return None
    controller = ct.get("m_Controller") or {}
    machines = controller.get("m_StateMachineArray") or []
    if not machines:
        return None
    sm = machines[0]["data"]
    states = sm.get("m_StateConstantArray") or []
    clips = ct.get("m_AnimationClips") or []
    values = (controller.get("m_Values") or {}).get("data", {}).get("m_ValueArray", [])
    event_ids = set()
    for s in states:
        for t in s["data"].get("m_TransitionConstantArray", []):
            for c in t["data"].get("m_ConditionConstantArray", []):
                event_ids.add(c["data"]["m_EventID"])
    is_open_id = None
    for v in values:
        if v["m_ID"] in event_ids and v.get("m_Type") == 4:
            is_open_id = v["m_ID"]
            break
    if is_open_id is None:
        return None

    def clip_of(state):
        d = state["data"]
        trees = d.get("m_BlendTreeConstantArray") or []
        if not trees:
            return None
        nodes = trees[0]["data"].get("m_NodeArray") or []
        if not nodes:
            return None
        clip_id = nodes[0]["data"].get("m_ClipID", -1)
        if clip_id < 0 or clip_id >= len(clips):
            return None
        if d.get("m_Speed", 1.0) <= 0:
            return None
        reader = ex.pptr(ctrl, clips[clip_id]).deref()
        length = reader.read_typetree().get("m_MuscleClip", {}).get("m_StopTime", 0.0)
        return {"reader": reader, "duration": length / abs(d.get("m_Speed", 1.0))}

    closed_index = None
    open_index = None
    for i, s in enumerate(states):
        for t in s["data"].get("m_TransitionConstantArray", []):
            for c in t["data"].get("m_ConditionConstantArray", []):
                cd = c["data"]
                if cd["m_EventID"] != is_open_id or cd["m_ConditionMode"] != 1:
                    continue
                dest = t["data"].get("m_DestinationState", -1)
                if 0 <= dest < len(states) and dest != i:
                    closed_index, open_index = i, dest
    if closed_index is None:
        return None
    closed = clip_of(states[closed_index])
    opened = clip_of(states[open_index])
    if closed is None or opened is None:
        return None
    # The open state's clip holds the resting open pose; the closed state's clip runs from the
    # open pose to the authored one, so its stop keys are the closed pose.
    open_keys = _clip_keys(opened["reader"], anim_go)
    closed_keys = _clip_keys(closed["reader"], anim_go)
    panels = []
    for path, open_value in open_keys.items():
        closed_value = closed_keys.get(path)
        if closed_value is None:
            continue
        delta = [open_value[k] - closed_value[k] for k in range(3)]
        if all(abs(v) < 1e-6 for v in delta):
            continue
        match = _find_go(anim_go, path)
        if match is None:
            continue
        full_path = _path_to(match, root_go)
        if full_path is None:
            continue
        parent = _transform(match).m_Father
        parent_go = parent.read().m_GameObject.read() if parent.m_PathID else root_go
        parent_rel = _pose_relative(parent_go, root_go)
        if parent_rel is None:
            continue
        root_delta = [sum(parent_rel[r][k] * delta[k] for k in range(3)) for r in range(3)]
        panels.append({"path": full_path, "delta": root_delta})
    if not panels:
        return None
    return {
        "open_time": max(opened["duration"], 0.001),
        "close_time": max(closed["duration"], 0.001),
        "panels": panels,
    }


def _clip_keys(clip_reader, anim_go) -> dict[str, list[float]]:
    """The clip's `m_LocalPosition` stop keys by hierarchy path from the animator."""
    tree = clip_reader.read_typetree()
    binds = tree.get("m_ClipBindingConstant", {}).get("genericBindings", [])
    deltas = tree.get("m_MuscleClip", {}).get("m_ValueArrayDelta", [])
    starts = _curve_start(tree)
    out = {}
    for i, b in enumerate(binds):
        if b.get("attribute") != 1 or b.get("typeID") != 4 or b.get("customType") != 0:
            continue
        first = starts.get(i, 0)
        if first + 2 >= len(deltas):
            continue
        path = _crc_path(b["path"], anim_go)
        if path is None:
            continue
        out[path] = [deltas[first + k]["m_Stop"] for k in range(3)]
    return out


def _crc_path(hash_value, anim_go) -> str | None:
    """The hierarchy path from `anim_go` whose CRC32 is `hash_value`."""
    match = []

    def walk(go, path):
        if match:
            return
        t = _transform(go)
        if t is None:
            return
        for child_ptr in t.m_Children:
            child = child_ptr.read()
            child_go = child.m_GameObject.read()
            child_path = f"{path}/{child_go.m_Name}" if path else child_go.m_Name
            if _crc(child_path) == hash_value:
                match.append(child_path)
                return
            walk(child_go, child_path)

    walk(anim_go, "")
    return match[0] if match else None


def _find_go(anim_go, path):
    """The GameObject at a hierarchy path below `anim_go`."""
    if not path:
        return None
    cur = anim_go
    for part in path.split("/"):
        found = None
        t = _transform(cur)
        if t is None:
            return None
        for child_ptr in t.m_Children:
            child_go = child_ptr.read().m_GameObject.read()
            if child_go.m_Name == part:
                found = child_go
                break
        if found is None:
            return None
        cur = found
    return cur


def door_animation(ex, owner, tree, root_go) -> dict | None:
    """The door's animation settings, or None when it has no usable Animator."""
    ref = tree.get("MainAnimator") or {}
    if not ref.get("m_PathID"):
        return None
    try:
        anim = ex.pptr(owner, ref).deref()
        anim_tree = anim.read_typetree()
        ctrl_ref = anim_tree.get("m_Controller") or {}
        if not ctrl_ref.get("m_PathID"):
            return None
        ctrl = ex.pptr(anim, ctrl_ref).deref()
        ct = ctrl.read_typetree()
        anim_go = anim.read().m_GameObject.read()
    except Exception:  # noqa: BLE001
        return None
    controller = ct.get("m_Controller") or {}
    machines = controller.get("m_StateMachineArray") or []
    if not machines:
        return None
    sm = machines[0]["data"]
    states = sm.get("m_StateConstantArray") or []
    clips = ct.get("m_AnimationClips") or []
    values = (controller.get("m_Values") or {}).get("data", {}).get("m_ValueArray", [])
    # Animator.StringToHash("isOpen"); condition mode 1 = If(true), 2 = IfNot. Find the bool
    # parameter the state transitions use (a controller may carry other bools, e.g. isMoving).
    event_ids = set()
    for s in states:
        for t in s["data"].get("m_TransitionConstantArray", []):
            for c in t["data"].get("m_ConditionConstantArray", []):
                event_ids.add(c["data"]["m_EventID"])
    is_open_id = None
    for v in values:
        if v["m_ID"] in event_ids and v.get("m_Type") == 4:
            is_open_id = v["m_ID"]
            break
    if is_open_id is None:
        return None

    def clip_of(state):
        d = state["data"]
        trees = d.get("m_BlendTreeConstantArray") or []
        if not trees:
            return None
        nodes = trees[0]["data"].get("m_NodeArray") or []
        if not nodes:
            return None
        node = nodes[0]["data"]
        clip_id = node.get("m_ClipID", -1)
        if clip_id < 0 or clip_id >= len(clips):
            return None
        speed = d.get("m_Speed", 1.0)
        if speed == 0:
            return None
        reader = ex.pptr(ctrl, clips[clip_id]).deref()
        length = reader.read_typetree().get("m_MuscleClip", {}).get("m_StopTime", 0.0)
        return {
            "reader": reader,
            "duration": length / abs(speed),
            "reverse": speed < 0,
        }

    def transition_duration(state, want_open):
        mode = 1 if want_open else 2
        for t in state["data"].get("m_TransitionConstantArray", []):
            td = t["data"]
            for c in td.get("m_ConditionConstantArray", []):
                cd = c["data"]
                if cd["m_EventID"] == is_open_id and cd["m_ConditionMode"] == mode:
                    if td.get("m_HasFixedDuration", True):
                        return td.get("m_TransitionDuration", 0.0)
                    return 0.0
        return 0.0

    # The closed rest state is the one whose isOpen=true transition leads to the open state.
    # (The machine's default state is not always the closed one: the gate, bulk and prison
    # controllers default to the state that plays the opening clip.)
    closed_index = None
    open_index = None
    for i, s in enumerate(states):
        for t in s["data"].get("m_TransitionConstantArray", []):
            td = t["data"]
            for c in td.get("m_ConditionConstantArray", []):
                cd = c["data"]
                if cd["m_EventID"] == is_open_id and cd["m_ConditionMode"] == 1:
                    dest = td["m_DestinationState"]
                    if dest < len(states) and dest != i:
                        closed_index, open_index = i, dest
    if closed_index is None:
        return None
    closed_state = states[closed_index]
    open_state = states[open_index]
    closed = clip_of(closed_state)
    opened = clip_of(open_state)
    if closed is None or opened is None:
        return None
    open_time = opened["duration"] + transition_duration(closed_state, True)
    close_time = closed["duration"] + transition_duration(open_state, False)
    # Read panel travel from the clip that plays closed -> open in forward time: the open
    # state's clip when it plays forward, otherwise the closed state's clip (which then plays
    # open -> closed forward, so its start -> stop delta is negated below).
    if not opened["reverse"]:
        panels = _panels(ex, owner, opened["reader"], anim_go, root_go)
    else:
        panels = _panels(ex, owner, closed["reader"], anim_go, root_go)
        for p in panels:
            p["delta"] = [-v for v in p["delta"]]
    state = _state_panels(ex, owner, tree, root_go, panels)
    return {
        "open_time": open_time,
        "close_time": close_time,
        "open_reverse": opened["reverse"],
        "close_reverse": closed["reverse"],
        "panels": panels,
        "state": state,
    }