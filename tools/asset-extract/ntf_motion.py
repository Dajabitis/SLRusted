"""Dedicated HelicopterFlightPath samples during rope ejection, in sequence space."""
import bisect
import math
from functools import lru_cache


def _dot(a, b):
    return sum(x*y for x, y in zip(a, b))


def _unit(a):
    length = math.hypot(*a)
    return [x/length for x in a] if length else [0.] * 3


def _cross(a, b):
    return [a[i-2]*b[i-1] - a[i-1]*b[i-2] for i in range(3)]


def _curve(keys, time):
    if time <= keys[0]["time"]:
        return keys[0]["value"]
    for a, b in zip(keys, keys[1:]):
        if time <= b["time"]:
            if a["weightedMode"] or b["weightedMode"]:
                raise ValueError("weighted helicopter curve requires a new sampler")
            width = b["time"] - a["time"]
            t = (time - a["time"]) / width
            return (a["value"] * (1+2*t)*(1-t)**2 + b["value"] * (3-2*t)*t*t
                    + width*t*(1-t)*((1-t)*a["outSlope"] - t*b["inSlope"]))
    return keys[-1]["value"]


@lru_cache
def _physics(data_dir):
    import UnityPy
    managers = UnityPy.load(str(data_dir / "globalgamemanagers"))
    values = {o.type.name: o.read_typetree() for o in managers.objects
              if o.type.name in ("TimeManager", "PhysicsManager", "TagManager")}
    step = values["TimeManager"]["Fixed Timestep"]
    rate = step["m_Rate"]
    gravity = values["PhysicsManager"]["m_Gravity"]
    return (step["m_Count"] * rate["m_Denominator"] / rate["m_Numerator"],
            [gravity[k] for k in "xyz"], values["TagManager"]["layers"].index("Default"))


def _forward(rotation):
    x, y, z, w = rotation
    return [2*(x*z+w*y), 2*(y*z-w*x), 1-2*(x*x+y*y)]


def _spline(controls, parameter):
    i = min(int(parameter), len(controls)-4)
    t = parameter-i
    for a,b,c,d in zip(*controls[i:i+4]):
        # Uniform cubic B-spline, with first and second derivatives.
        p = (a+4*b+c)/6
        v = (c-a)/2
        q = (a-2*b+c)/2
        r = (d-3*c+3*b-a)/6
        yield p+t*(v+t*(q+t*r)), v+t*(2*q+3*t*r), 2*q+6*t*r


def _poses(waypoints, samples, animation, gravity, step):
    controls = []
    for waypoint in waypoints:
        x, _, z = _forward(waypoint["local_rotation"])
        yaw = math.atan2(x, z)
        if controls:
            yaw = controls[-1][3] + math.remainder(yaw-controls[-1][3], math.tau)
        controls.append([*waypoint["local_position"], yaw])
    controls.insert(0, [2*a-b for a,b in zip(controls[0],controls[1])])
    controls.append([2*a-b for a,b in zip(controls[-1],controls[-2])])
    lengths = [0.]
    last = controls[1][:3]
    for i in range(1, (len(controls)-3)*samples+1):
        pos = [p for p,_,_ in _spline(controls, i/samples)][:3]
        lengths.append(lengths[-1]+math.dist(last,pos))
        last = pos

    def field(name):
        return animation[f"<{name}>k__BackingField"]

    progress = field("ProgressCurve")["m_Curve"]
    banking = field("BankingIntensityOverTime")["m_Curve"]
    response = field("BankingResponse")
    tilt = math.radians(field("MaxTilt"))
    start = field("RopeToggleTime")
    for frame in range(math.ceil((progress[-1]["time"]-start)/step)+1):
        time = start+frame*step
        lo, mid, hi = [_curve(progress, t)*lengths[-1] for t in (time-response,time,time+response)]
        j = max(1,min(len(lengths)-1,bisect.bisect_right(lengths,mid)))
        frac = (mid-lengths[j-1])/(lengths[j]-lengths[j-1])
        values, first, second = zip(*_spline(controls,(j-1+frac)/samples))
        tangent = _unit(first[:3])
        curvature = [(v-t*_dot(second,tangent))/_dot(first[:3],first[:3])
                     for v,t in zip(second,tangent)]
        speed = (hi-lo)/(2*response)
        accel = (hi+lo-2*mid)/(response*response)
        force = [(t*(accel+speed*field("DragCoefficient"))+k*speed*speed)*_curve(banking,time)-g
                 for t,k,g in zip(tangent,curvature,gravity)]
        x,y,z = force
        angle = min(tilt, math.atan2(math.hypot(x,z), y))
        up = [a*math.sin(angle) for a in _unit([x,0,z])]
        up[1] = math.cos(angle)
        heading = [math.sin(values[3]),0,math.cos(values[3])]
        right = _unit(_cross(up,heading))
        yield values[:3], (right,up,_cross(right,up))


def deployment_motion(ex, path, tree, root, animation, details, ropes, helicopter, dummy_reader, dummy):
    from facility import relative_transform
    step, gravity, layer = _physics(ex.data_dir)
    waypoints = [relative_transform(ex, path, p, root) for p in tree["<Waypoints>k__BackingField"]]
    frames = list(_poses(waypoints, tree["<SamplesPerSegment>k__BackingField"], animation, gravity, step))
    lines = []
    for ref in ropes:
        obj = ex.pptr(details, ref).deref()
        anim = ex.typetree(obj, ex.script_name(obj))
        go = ex.game_object(obj)
        components = (c.component.deref() for c in go.m_Component)
        deployer = next(c for c in components if c.type.name == "MonoBehaviour"
                        and ex.script_name(c).endswith(".HelicopterRopeDeployer"))
        params = ex.typetree(deployer, ex.script_name(deployer))
        local = relative_transform(ex, details, ref, helicopter)
        anchors = []
        for pos, basis in frames:
            rows = list(zip(*basis))
            anchors.append([p + _dot(row,local["local_position"]) for p,row in zip(pos,rows)])
        launch = math.ceil(anim["_deployDelay"]/step)
        rows = zip(*frames[min(launch,len(frames)-1)][1])
        direction = [_dot(row,_forward(local["local_rotation"])) for row in rows]
        lines.append(dict(anchors=anchors, direction=direction, delay=anim["_deployDelay"],
                          packed=anim["_packedLength"], ejection=anim["_ejectionSpeed"],
                          length=params["_length"], segments=params["_segmentCount"],
                          iterations=params["_solverIterations"], damping=params["_damping"]))
    pose = relative_transform(ex, dummy_reader, dummy["_rappelingReferencePose"], ex.game_object(dummy_reader))
    return dict(lines=lines, step=step, gravity=gravity, ground_mask=1 << layer,
                toggle=animation["<RopeToggleTime>k__BackingField"], reference=pose["local_position"])
