"""Resolve authored PB2 emergency buttons to door components within their prefab."""
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import runtime_export as runtime

BUTTON = "Interactables.Interobjects.EmergencyDoorRelease"


def main(ref, world):
    ex = runtime.Dedicated(ref, None)
    data = json.loads((world / "identities.json").read_bytes())
    owners = {o["source_key"]: o for o in data["nested"]}
    env = ex.load("sharedassets2.assets")
    sf = next(iter(env.files.values()))
    result = {}
    for key, owner in owners.items():
        if not any(b["script"] == BUTTON for b in owner["behaviours"]):
            continue
        def components(obj):
            go = obj.parse_monobehaviour_head().m_GameObject.read()
            return [c.component.deref() for c in go.m_Component if c.component.deref().type.name == "MonoBehaviour"]

        identity = sf.objects[int(key.split(":")[1])]
        button, = [c for c in components(identity) if ex.script_name(c) == BUTTON]
        tree = ex.typetree(button, BUTTON)
        pointer = tree["_controlledDoor"]
        runtime.e.guard(pointer["m_FileID"] == 0, "external controlled door")
        door = sf.objects[pointer["m_PathID"]]
        target, = [c for c in components(door) if ex.script_name(c) == "Mirror.NetworkIdentity"]
        target_key = "sharedassets2.assets:" + str(target.path_id)
        controlled = owners[target_key]
        runtime.e.guard(controlled["root"] == owner["root"], "cross-prefab door")
        slot, = [i for i, b in enumerate(controlled["behaviours"]) if b["script"] == ex.script_name(door) and "/" not in b["path"]]
        index, = [i for i, b in enumerate(owner["behaviours"]) if b["script"] == BUTTON]
        collider, = [c for c in owner["colliders"] if (c.get("target") or {}).get("script") == BUTTON]
        runtime.e.guard(collider["point"] == [0, 0, 0], "unexpected collider offset")
        result[key] = dict(target=target_key, door=slot, component=index,
                           collider=collider["collider_id"], timer=tree["_initialTimer"])
    runtime.e.guard(len(result) == 21, "incomplete PB2 release controls")
    runtime.dump(world / "emergency.json", result)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))

