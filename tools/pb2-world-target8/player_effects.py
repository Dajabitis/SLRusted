"""Read the actual PB2 Player effects subtree without fallback values."""
import json
import sys
from pathlib import Path

import UnityPy
from UnityPy.helpers.Tpk import get_typetree_node
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(1, str(Path(__file__).resolve().parents[1] / "asset-extract"))
import authored_mirror_five as e
import room_values
from scene_values import SCRIPTS
from catalog_scripts import CATALOG
from items import _curve

PLAYER = "44b3d111a53f982abbf4214935c6e76126a38611ec19386dd19a7975a0295243"
FRAGMENT = "1c602818de724aaf9ef012f6fdfebaef9a3b47d6cd2ebb43c28c095906d411a2"
HYPO = "InventorySystem.Items.Usables.Scp244.Hypothermia."
FIELDS = {
    HYPO + "TemperatureSubEffect": ("_maxExitTemp", "_temperatureDrop"),
    HYPO + "InstantStatusSubEffect": ("_decaySpeed", "_maxExposure", "_movementSpeedMultiplier",
                                      "_searchTimeAdditionIncrease", "_searchTimeMultiplierIncrease", "_weaponStats"),
    HYPO + "HumeShieldSubEffect": ("_hsSustainTime", "_hsDecreaseStartTime", "_hsDecreaseAbsolute",
                                   "_hsDecreasePerExposure"),
    "CustomPlayerEffects.Disabled": ("SpeedMultiplier",),
}


def export(ref, prior, player, scripts, fragment):
    catalog = json.loads(e.pinned(prior, CATALOG))
    report = json.loads(e.pinned(player, PLAYER))
    order = json.loads(e.pinned(scripts, SCRIPTS))["rows"][report["source_key"]]
    effects = json.loads(e.pinned(fragment, FRAGMENT))["sections"]["status_effects"]
    entries = {s["component"]: s["script"] for s in order}
    rel = "SCPSL_Data/resources.assets"
    src, = UnityPy.load(e.pinned(ref / rel, catalog["inputs"][rel])).files.values()
    gen = room_values.generator(ref, str(src.unity_version),
                                ("Unity.RenderPipelines.HighDefinition.Runtime.dll",
                                 "Pooling.dll", "Unity.RenderPipelines.Core.Runtime.dll"))
    seen = set()
    rows = []

    def local(ptr):
        e.guard(ptr.m_FileID == 0, "External effect object")
        return src.objects[ptr.m_PathID]

    def visit(owner, active):
        e.guard(owner.path_id not in seen, "Repeated effect owner")
        seen.add(owner.path_id)
        go = owner.read()
        active = active and bool(go.m_IsActive)
        components = [local(slot.component) for slot in go.m_Component]
        for obj in components:
            if obj.type.name != "MonoBehaviour":
                continue
            name = entries[obj.path_id]
            if name not in effects and name not in FIELDS and name != HYPO + "DamageSubEffect":
                continue
            row = dict(script=name, component=obj.path_id, active=active)
            node = gen.get_nodes_up("Northwood.SCPSL.dll", name)
            native = get_typetree_node(obj.class_id, obj.version)
            node.m_Children = list(native.m_Children) + list(node.m_Children[4:])
            if node.m_Children[-1].m_Type == "ManagedReferencesRegistry":
                node.m_Children = list(node.m_Children[:-1])
                row["registry_excluded"] = True
            tree = obj.read_typetree(nodes=node, check_read=not row.get("registry_excluded"))
            if "TimeBetweenTicks" in tree:
                row["time_between_ticks"] = tree["TimeBetweenTicks"]
            if name == "CustomPlayerEffects.SeveredHands":
                row["tick_damage"] = tree["_tickDamage"]
            if name == "CustomPlayerEffects.SeveredEyes":
                row["tick_damage"] = tree["_damagePerTick"]
            if name in FIELDS:
                row["parameters"] = {k: tree[k] for k in FIELDS[name]}
            if name == HYPO + "DamageSubEffect":
                row["parameters"] = {"_damageOverTemperature": _curve(tree["_damageOverTemperature"])}
            if "<StackMultipliers>k__BackingField" in tree:
                row["cola_stacks"] = [
                    {dest: stack[k] for k, dest in (("<SpeedMultiplier>k__BackingField", "speed_multiplier"),
                     ("DamageAmount", "damage_amount"), ("HealAmount", "heal_amount")) if k in stack}
                    for stack in tree["<StackMultipliers>k__BackingField"]]
            rows.append(row)
        transform, = [c for c in components if c.type.name in ("Transform", "RectTransform")]
        for child in transform.read().m_Children:
            visit(local(local(child).read().m_GameObject), active)

    visit(src.objects[report["effects_root"]], True)
    e.guard(set(effects).issubset({r["script"] for r in rows}), "Missing effect type")
    e.guard([r["component"] for r in rows] == [s["component"] for s in order
            if s["script"] in effects or s["script"] in FIELDS or s["script"] == HYPO + "DamageSubEffect"],
            "Effect order disagreement")
    return dict(complete_runtime=False, build=27538155, effects=rows)


if __name__ == "__main__":
    ref, prior, player, scripts, fragment, output = map(Path, sys.argv[1:])
    report = export(ref, prior, player, scripts, fragment)
    raw = json.dumps(report, indent=2, allow_nan=False)
    with output.open("x", encoding="utf8") as file:
        file.write(raw)
    print(len(report["effects"]))
