"""The OH-58D's animation, for the server's collision world.

`Outside.prefab` puts three capsule colliders under `Chopper/OH-58D/Colliders`. They have no
rigidbody: Unity moves them with the `OH-58D` Transform, which the `OH-58D` Animator drives from
`Startup.anim` / `Landing.anim` / `Landed.anim` (`OH-58D.controller`). The `Startup` clip also
switches the `Colliders` GameObject off between 6.25 s and 24.8667 s (`m_IsActive`), so a static
copy of those colliders blocks players where the client has nothing.

`chopper.json` carries, per clip, the *world delta* of `OH-58D` relative to its authored pose at
keyframe times (position + quaternion in prefab-root space) and the stepped `Colliders/m_IsActive`
keys. The delta is extracted from the compiled `m_StreamedClip` or, for a clip compiled as constant
curves such as `Landed`, `m_ConstantClip` (the `.anim` sources are not available to the server), so
the server follows the same root curves as the client. Keyframes are sampled with Unity's Hermite
coefficients; the runtime interpolates between them. `OH-58D.controller` contributes the three
transition durations and exit times, so the server does not hardcode controller values either.

Nothing here is committed: the JSON lands in git-ignored data/world/.
"""

from __future__ import annotations

import math
import struct
import zlib

from mapgen import _mul

CLIPS = ("Startup", "Landing", "Landed")
# AnimationClipBindingConstant.FindBinding: Transform position/euler take three curve ids,
# rotation takes four, anything else one. The streamed clip's curve index is the running total.
TRANSFORM_CURVE_COUNT = {1: 3, 2: 4, 3: 3, 4: 3}
PATH_COLLIDERS = zlib.crc32(b"Colliders") & 0xFFFFFFFF
ATTR_IS_ACTIVE = zlib.crc32(b"m_IsActive") & 0xFFFFFFFF


def _hash(text: str) -> int:
    """`Animator.StringToHash`: CRC32 of the UTF-8 path/attribute."""
    return zlib.crc32(text.encode("utf-8")) & 0xFFFFFFFF


def _qmul(a, b):
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]


def _qconj(q):
    return [-q[0], -q[1], -q[2], q[3]]


def _qrotate(q, v):
    u, w = q[:3], q[3]
    cross = lambda a, b: [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]  # noqa: E731
    t = [2 * c for c in cross(u, v)]
    ut = cross(u, t)
    return [v[i] + w * t[i] + ut[i] for i in range(3)]


def _qnormal(q):
    n = math.sqrt(sum(v * v for v in q))
    return [v / n for v in q] if n > 0 else [0.0, 0.0, 0.0, 1.0]


def _euler_quat(x: float, y: float, z: float):
    """Unity's `Quaternion.Euler(x, y, z)`: z, then x, then y, in degrees."""
    cx, cy, cz = (math.cos(math.radians(a) * 0.5) for a in (x, y, z))
    sx, sy, sz = (math.sin(math.radians(a) * 0.5) for a in (x, y, z))
    return [
        sx * cy * cz + cx * sy * sz,
        cx * sy * cz - sx * cy * sz,
        cx * cy * sz + sx * sy * cz,
        cx * cy * cz - sx * sy * sz,
    ]


def _matrix_basis(m):
    """Translation, quaternion and per-axis scale of a Unity Transform matrix (columns)."""
    basis = [[m[r][c] for r in range(3)] for c in range(3)]
    scale = [math.sqrt(sum(v * v for v in col)) for col in basis]
    if min(scale) < 1e-8:
        raise ValueError("degenerate chopper transform")
    r = [[col[i] / scale[c] for i in range(3)] for c, col in enumerate(basis)]
    trace = r[0][0] + r[1][1] + r[2][2]
    if trace > 0.0:
        s = math.sqrt(trace + 1.0) * 2.0
        q = [(r[2][1] - r[1][2]) / s, (r[0][2] - r[2][0]) / s, (r[1][0] - r[0][1]) / s, s * 0.25]
    elif r[0][0] > r[1][1] and r[0][0] > r[2][2]:
        s = math.sqrt(1.0 + r[0][0] - r[1][1] - r[2][2]) * 2.0
        q = [s * 0.25, (r[0][1] + r[1][0]) / s, (r[0][2] + r[2][0]) / s, (r[2][1] - r[1][2]) / s]
    elif r[1][1] > r[2][2]:
        s = math.sqrt(1.0 + r[1][1] - r[0][0] - r[2][2]) * 2.0
        q = [(r[0][1] + r[1][0]) / s, s * 0.25, (r[1][2] + r[2][1]) / s, (r[0][2] - r[2][0]) / s]
    else:
        s = math.sqrt(1.0 + r[2][2] - r[0][0] - r[1][1]) * 2.0
        q = [(r[0][2] + r[2][0]) / s, (r[1][2] + r[2][1]) / s, s * 0.25, (r[1][0] - r[0][1]) / s]
    return [m[0][3], m[1][3], m[2][3]], _qnormal(q), scale


def _streamed_frames(clip):
    """Decode `m_StreamedClip.data`: time, key count, then (curve id, four float coefficients)."""
    data = clip.m_MuscleClip.m_Clip.data.m_StreamedClip.data
    raw = struct.pack("<" + "I" * len(data), *data)
    frames = []
    offset = 0
    while offset + 8 <= len(raw):
        time, count = struct.unpack_from("<fi", raw, offset)
        offset += 8
        keys = []
        for _ in range(count):
            index, *coeff = struct.unpack_from("<i4f", raw, offset)
            offset += 20
            keys.append((index, coeff))
        frames.append((time, keys))
    return frames


def _binding_curves(clip):
    """Map curve ids to their binding, the way `AnimationClipBindingConstant.FindBinding` does."""
    out, index = [], 0
    for binding in clip.m_ClipBindingConstant.genericBindings:
        curves = TRANSFORM_CURVE_COUNT.get(binding.attribute, 1) if binding.typeID == 4 else 1
        out.extend((index + i, binding) for i in range(curves))
        index += curves
    return dict(out)


def _constant_values(clip):
    """Values of a clip compiled as `m_ConstantClip`, indexed like the streamed curve ids."""
    values = [float(v) for v in clip.m_MuscleClip.m_Clip.data.m_ConstantClip.data]
    out, index = {}, 0
    for binding in clip.m_ClipBindingConstant.genericBindings:
        curves = TRANSFORM_CURVE_COUNT.get(binding.attribute, 1) if binding.typeID == 4 else 1
        if index + curves > len(values):
            raise RuntimeError(f"{clip.m_Name}: constant curve data is too short")
        out.update({index + i: values[index + i] for i in range(curves)})
        index += curves
    return out


def _raw_axis(ids, by_curve):
    """Raw streamed keys for one axis: `[time, coeff0, coeff1, coeff2, value]`."""
    if not ids:
        return []
    return [
        [time, *coeff]
        for time, coeff in sorted(by_curve.get(ids[0], []))
        if -1e30 < time < 1e6
    ]


def _constant_axis(id_, values, duration: float):
    """A constant curve as two stepped Hermite keys, in the same layout as `_raw_axis`."""
    value = float(values[id_])
    return [[0.0, 0.0, 0.0, 0.0, value], [duration, 0.0, 0.0, 0.0, value]]


def _find_hierarchy(env):
    """The `OH-58D` GameObject with the chopper's collider subtree and its parent transform."""
    for obj in env.objects:
        if obj.type.name != "GameObject":
            continue
        go = obj.read()
        if go.m_Name != "OH-58D":
            continue
        components = [c.component.deref() for c in go.m_Component]
        if not any(reader.type.name == "Animator" for reader in components):
            continue
        transform = next(
            reader.read() for reader in components if reader.type.name == "Transform"
        )
        children = [c.read().m_GameObject.read().m_Name for c in transform.m_Children]
        if "Colliders" not in children:
            continue
        parent = transform.m_Father.deref().read()
        basis = _matrix_basis(_parent_matrix(parent))
        origin = (
            [transform.m_LocalPosition.x, transform.m_LocalPosition.y, transform.m_LocalPosition.z],
            [transform.m_LocalRotation.x, transform.m_LocalRotation.y,
             transform.m_LocalRotation.z, transform.m_LocalRotation.w],
            [transform.m_LocalScale.x, transform.m_LocalScale.y, transform.m_LocalScale.z],
        )
        return basis, origin
    raise RuntimeError("OH-58D with an Animator and a Colliders child was not found")


def _local_matrix(transform):
    """4x4 TRS from the transform's own serialized fields."""
    p, q, s = transform.m_LocalPosition, transform.m_LocalRotation, transform.m_LocalScale
    fake = type("T", (), {})()
    fake.m_LocalPosition, fake.m_LocalRotation, fake.m_LocalScale = p, q, s
    from mapgen import _trs

    return _trs(fake)


def _parent_matrix(transform):
    """Prefab root -> the transform's parent (the caller passes the parent's Transform)."""
    chain = []
    while transform is not None:
        chain.append(transform)
        if not transform.m_Father.path_id:
            break
        transform = transform.m_Father.deref().read()
    matrix = [[1.0 if i == j else 0.0 for j in range(4)] for i in range(4)]
    for node in reversed(chain):
        matrix = _mul(matrix, _local_matrix(node))
    return matrix


def _delta_curves(position, origin, parent):
    """Turn authored root-position curves into the delta a moving body must apply.

    `M0^-1 * M` has translation `q0^-1 * parent_scale * (position - authored_position)`. The four
    Hermite scalars of each axis transform by the same linear map, so the runtime can evaluate the
    delta with Unity's own curve formula rather than approximating it.
    """
    parent_scale = parent[2]
    q0_inv = _qconj(_qnormal(origin[1]))
    offset = _qrotate(q0_inv, [parent_scale[i] * origin[0][i] for i in range(3)])
    times = [key[0] for key in position[0]]
    if any([key[0] for key in axis] != times for axis in position):
        raise RuntimeError("chopper position axes have different key times")

    def rotate(scalars):
        scaled = [parent_scale[i] * scalars[i] for i in range(3)]
        return _qrotate(q0_inv, scaled)

    out = [[], [], []]
    for index, time in enumerate(times):
        coeffs = [rotate([axis[index][slot] for axis in position]) for slot in range(1, 4)]
        value = rotate([axis[index][4] for axis in position])
        for axis in range(3):
            out[axis].append([
                time,
                coeffs[0][axis],
                coeffs[1][axis],
                coeffs[2][axis],
                value[axis] - offset[axis],
            ])
    return out


_MISSING = object()


def _field(obj, *names, default=_MISSING):
    """Read a serialized Unity field, tolerating the few UnityPy renames."""
    for name in names:
        if hasattr(obj, name):
            return getattr(obj, name)
    if default is _MISSING:
        raise RuntimeError(f"AnimatorController object has none of {names}")
    return default


def _deref(value):
    """Resolve a Unity PPtr while leaving plain reader objects alone."""
    read = getattr(value, "read", None)
    return read() if callable(read) else value


def _compiled_transitions(tree: dict) -> dict:
    """Read Unity's player-build ControllerConstant and its hashed state names."""
    names = dict(tree["m_TOS"])
    controller = tree["m_Controller"]
    layer = controller["m_LayerArray"][0]["data"]
    machine = controller["m_StateMachineArray"][layer["m_StateMachineIndex"]]["data"]
    states = [entry["data"] for entry in machine["m_StateConstantArray"]]
    if names[states[machine["m_DefaultState"]]["m_NameID"]] != "Startup":
        raise RuntimeError("OH-58D default state is not Startup")
    by_name = {names[state["m_NameID"]]: state for state in states}
    if set(CLIPS) - by_name.keys():
        raise RuntimeError(f"OH-58D states missing: {sorted(set(CLIPS) - by_name.keys())}")

    def edge(source: str, destination: str, triggered: bool) -> dict:
        for item in by_name[source]["m_TransitionConstantArray"]:
            transition = item["data"]
            index = transition["m_DestinationState"]
            if index >= len(states) or names[states[index]["m_NameID"]] != destination:
                continue
            has_exit = bool(transition["m_HasExitTime"])
            conditions = [entry["data"] for entry in transition["m_ConditionConstantArray"]]
            if triggered:
                if has_exit or not any(names.get(c["m_EventID"]) == "Play" for c in conditions):
                    continue
            elif not has_exit:
                continue
            return {
                "blend": float(transition["m_TransitionDuration"]),
                "exit": float(transition["m_ExitTime"]) if has_exit else None,
            }
        raise RuntimeError(f"OH-58D transition {source} -> {destination} not found")

    return {
        "startup_to_landing": edge("Startup", "Landing", True),
        "landing_to_landed": edge("Landing", "Landed", False),
        "landed_to_startup": edge("Landed", "Startup", False),
    }


def _controller_transitions(env) -> dict:
    """`OH-58D.controller`'s three edges, with their blend and normalized exit times."""
    for obj in env.objects:
        if obj.type.name != "AnimatorController":
            continue
        controller = obj.read()
        if getattr(controller, "m_Name", None) != "OH-58D":
            continue
        if not hasattr(controller, "m_AnimatorLayers"):
            return _compiled_transitions(obj.read_typetree())
        layer = _field(controller, "m_AnimatorLayers")[0]
        machine = _deref(_field(layer, "m_StateMachine"))
        default = _deref(_field(machine, "m_DefaultState"))
        if _field(default, "m_Name") != "Startup":
            raise RuntimeError(f"OH-58D default state is {_field(default, 'm_Name')}, not Startup")
        states = {}
        for child in _field(machine, "m_ChildStates", default=[]):
            state = _deref(_field(child, "m_State"))
            states[_field(state, "m_Name")] = state
        if set(CLIPS) - states.keys():
            raise RuntimeError(f"OH-58D states missing: {sorted(set(CLIPS) - states.keys())}")

        def edge(source: str, destination: str, triggered: bool) -> dict:
            for reference in _field(states[source], "m_Transitions", default=[]):
                transition = _deref(reference)
                target = _deref(_field(transition, "m_DstState"))
                if _field(target, "m_Name") != destination:
                    continue
                has_exit = bool(
                    _field(transition, "m_HasExitTime", "hasExitTime", default=False)
                )
                conditions = _field(transition, "m_Conditions", default=[])
                if triggered:
                    if has_exit or not conditions:
                        continue
                elif not has_exit:
                    continue
                return {
                    "blend": float(_field(transition, "m_TransitionDuration", "m_Duration")),
                    "exit": float(_field(transition, "m_ExitTime")) if has_exit else None,
                }
            raise RuntimeError(f"OH-58D transition {source} -> {destination} not found")

        return {
            "startup_to_landing": edge("Startup", "Landing", True),
            "landing_to_landed": edge("Landing", "Landed", False),
            "landed_to_startup": edge("Landed", "Startup", False),
        }
    raise RuntimeError("OH-58D AnimatorController not found")


def extract_chopper(ex, asset_files: list[str]) -> dict:
    env = ex.load(*asset_files)
    clips = {}
    for obj in env.objects:
        if obj.type.name != "AnimationClip":
            continue
        clip = obj.read()
        if clip.m_Name in CLIPS:
            clips[clip.m_Name] = clip
    missing = set(CLIPS) - set(clips)
    if missing:
        raise RuntimeError(f"chopper animation clips missing: {sorted(missing)}")

    parent, origin = _find_hierarchy(env)
    result = {
        "authored_rotation": _qnormal(origin[1]),
        "clips": {},
        "transitions": _controller_transitions(env),
    }
    for name in CLIPS:
        clip = clips[name]
        duration = float(clip.m_MuscleClip.m_StopTime)
        by_curve = {}
        for time, keys in _streamed_frames(clip):
            for index, coeff in keys:
                by_curve.setdefault(index, []).append((time, coeff))
        bindings = _binding_curves(clip)

        def binding_ids(path_hash, attribute):
            return sorted(
                i for i, b in bindings.items()
                if b.path == path_hash and b.attribute == attribute
            )

        position_id = binding_ids(0, 1)
        euler_id = binding_ids(0, 4)
        position = [_raw_axis([i], by_curve) for i in position_id]
        euler = [_raw_axis([i], by_curve) for i in euler_id]
        if not all(position) or not all(euler):
            # `Landed` compiles to constant curves: UnityPy reports no PositionCurves/EulerCurves
            # and an empty stream, but m_ConstantClip holds the same values in binding order.
            constants = _constant_values(clip)
            position = [_constant_axis(i, constants, duration) for i in position_id]
            euler = [_constant_axis(i, constants, duration) for i in euler_id]
        if len(position) != 3 or len(euler) != 3:
            raise RuntimeError(f"{name}: root position/euler curves not found")
        active_id = binding_ids(PATH_COLLIDERS, ATTR_IS_ACTIVE)
        active = [
            [t, *coeff]
            for t, coeff in (by_curve.get(active_id[0], []) if active_id else [])
            if -1e30 < t < 1e6
        ]
        result["clips"][name] = {
            "duration": duration,
            "position": _delta_curves(position, origin, parent),
            "euler": euler,
            "active": active,
        }
    return result
