"""Project stock SCP-953 voice events to client-side registry IDs.

No sounds, dialogue strings or subtitle text are exported. The PB2 client
looks up the audio take and localized subtitle by its original slot.
"""
from __future__ import annotations

from disguises import SCRIPT_FAST_RESOURCES, _backing

BASE = "PlayerRoles.PlayableScps.Scp953."
MANAGER = "PlayerRoles.Subroutines.VoiceLines.VoiceLineManagerSubroutine"
REGISTRY_TYPE = "PlayerRoles.Subroutines.VoiceLines.VoiceLineBase"


def extract_scp953_voice(ex):
    env = ex.load("resources.assets")

    def get(script):
        [(obj, found)] = [(obj, found) for _, obj, found in ex.monobehaviours(env, {script})]
        return obj, read(obj, found)

    def read(obj, script):
        tree = ex.typetree(obj, script)
        if tree is None:
            raise ValueError(f"unreadable {script}")
        return tree

    def deref(owner, ref):
        return ex.pptr(owner, ref).deref()

    def key(obj):
        return obj.assets_file.name, obj.path_id

    db, trees = get(SCRIPT_FAST_RESOURCES)
    [entry] = [p for p in trees["_resources"] if p["TypeName"].split(",")[0] == REGISTRY_TYPE]
    registry = {}
    lines = []
    for index, ref in enumerate(entry["Resources"]):
        obj = deref(db, ref)
        if key(obj) in registry:
            raise ValueError("ambiguous voice-line registry slot")
        registry[key(obj)] = index
        script = ex.script_name(obj)
        if script != BASE + "VoiceLines.Scp953VoiceLine":
            lines.append(None)
            continue
        tree = read(obj, script)
        durations = [
            _backing(c, "Pauses")[-1] - _backing(c, "Trim")["x"]
            for c in _backing(tree, "Clips")
        ]
        lines.append({"takes": durations, "repeat": _backing(tree, "RepeatPreventionCount")})

    def pool(owner, refs):
        ids = [registry[key(deref(owner, ref))] for ref in refs]
        if not ids or any(lines[i] is None for i in ids):
            raise ValueError("empty or incompatible SCP-953 voice pool")
        return ids

    owner, role = get(BASE + "Scp953Role")
    sub = deref(owner, _backing(role, "SubroutineModule"))
    managers = []
    for i, ref in enumerate(read(sub, ex.script_name(sub))["AllSubroutines"], 1):
        obj = deref(sub, ref)
        if ex.script_name(obj) == MANAGER:
            managers.append((i, obj))
    [(sync_index, manager)] = managers
    manager_data = read(manager, MANAGER)
    cooldown_obj = deref(manager, manager_data["_prevalidator"])
    cooldown = read(cooldown_obj, BASE + "VoiceLines.Scp953VoiceLinePrevalidator")
    wanted = {
        f"Scp953{key}Trigger": val for key, val in (
            ("RoundStart", "spawn"), ("Grapple", "grapple"), ("KillHuman", "kill"),
            ("Pain", "pain"), ("CassieAnnouncement", "cassie"),
            ("TeammateInteraction", "teammate"),
        )
    }
    out = {"version": 1, "sync_index": sync_index, "global_cooldown": cooldown["_globalCooldown"],
           "lines": lines}
    for index, ref in enumerate(_backing(manager_data, "Triggers")):
        obj = deref(manager, ref)
        script = ex.script_name(obj)
        name = wanted.get(script.rsplit(".", 1)[-1])
        if name is None:
            continue  # stock TestVoiceLineTrigger is a debug-only dummy action
        t = read(obj, script)
        row = out[name] = {"index": index}
        if name == "spawn":
            row.update(delay=t["_delay"], lines=pool(obj, t["_spawnLines"]))
        elif name == "grapple":
            row["lines"] = pool(obj, t["_grappleLines"])
        elif name == "kill":
            row["rules"] = [
                {"lines": pool(obj, _backing(rule, "Lines")),
                 "conditions": _backing(rule, "Conditions"),
                 "prevent_next": _backing(rule, "PreventNextCandidateChance"),
                 "items": _backing(rule, "Items"), "roles": _backing(rule, "Roles"),
                 "teams": _backing(rule, "Teams")}
                for rule in t["_voiceLines"]
            ]
        elif name == "cassie":
            row.update({name: pool(obj, t[key]["_randomLines"]) for name, key in (
                ("ntf", "_ntfSpawnwaveLine"), ("termination", "_scpTerminationLine"),
                ("warhead", "_warheadLine"),
            )})
        elif name == "teammate":
            speed = _backing(t, "AccumulationSpeedOverNormalizedDistance")
            row.update(radius=_backing(t, "DetectionRadius"),
                       damage_cooldown=_backing(t, "DamageCooldown"),
                       near_speed=speed["x"], far_speed=speed["y"],
                       invalidation=_backing(t, "FullyAccumulatedInvalidationTime"),
                       roles=[{"role": _backing(r, "Role"),
                               "lines": pool(obj, _backing(r, "VoiceLines"))}
                              for r in _backing(t, "Interactions")])
        elif name == "pain":
            animation, data = get(BASE + "Animations.DamagedAnimation")
            row.update(absolute_cooldown=_backing(data, "AbsoluteCooldown"),
                       heavy_cooldown=_backing(data, "HeavyDamageCooldown"),
                       heavy_threshold=_backing(data, "HeavyDamageThreshold"),
                       heavy_decay=_backing(data, "HeavyDamageDecay"),
                       health_threshold=data["_healthPercentThld"],
                       low_health=pool(animation, data["_healthThldLines"]["_lines"]),
                       shield_break=pool(animation, data["_hsBreakLines"]["_lines"]),
                       generic=pool(animation, data["_genericLines"]["_lines"]))
    if not set(wanted.values()) <= out.keys():
        raise ValueError("missing SCP-953 voice triggers")
    return out
