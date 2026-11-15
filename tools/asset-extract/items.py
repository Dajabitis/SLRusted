"""Extracts the item templates registered in FastResourcesDatabase (InventoryItemLoader's source).

Layout of items.json (consumed by crates/sl-world):
  items  one entry per ItemBase prefab, in database order:
           item_type, script, prefab, category, tier_flags,
           fields   scalar (and scalar list) serialized fields of the item script,
           pickup   the PickupDropModel prefab: its script, name, network asset id and fields
           firearm  for firearms: the subcomponents in AllSubcomponents order (their index is the
                    Autosync sync id) with their plain fields, and the EventManagerModule's
                    animation events (state hash, frame, clip sample rate and length, calls)
           throwable  the thrown grenade prefab, its fuse, throw settings and effect curves

Weights that are computed in code (constants, firearms, ammo, keycards) are resolved elsewhere;
see tools/schema-extract (item_weights) and the oracle item dump.
"""

from __future__ import annotations

SCRIPT_FAST_RESOURCES = "FastResources.FastResourcesDatabase"
ITEM_BASE_TYPE_NAME = "InventorySystem.Items.ItemBase, Assembly-CSharp"


def extract_items(ex) -> dict:
    env = ex.load("resources.assets")
    found = [(obj, ex.typetree(obj, script)) for _, obj, script in ex.monobehaviours(env, {SCRIPT_FAST_RESOURCES})]
    if len(found) != 1:
        raise RuntimeError(f"expected one FastResourcesDatabase, found {len(found)}")
    db_obj, db = found[0]
    pair = next((p for p in db["_resources"] if p["TypeName"] == ITEM_BASE_TYPE_NAME), None)
    if pair is None:
        raise RuntimeError("FastResourcesDatabase has no ItemBase entry")

    items = []
    for ref in pair["Resources"]:
        reader = ex.pptr(db_obj, ref).deref()
        script = ex.script_name(reader)
        tree = ex.typetree(reader, script)
        go = reader.read().m_GameObject.read()
        items.append({
            "item_type": tree["ItemTypeId"],
            "script": script,
            "scp914": _scp914(ex, go),
            "prefab": go.m_Name,
            "category": tree["Category"],
            "radio_ranges": _plain(tree.get("Ranges")) if script.endswith(".RadioItem") else None,
            "armor_ammo_limits": _plain(tree.get("AmmoLimits")) if script.endswith(".BodyArmor") else None,
            "armor_category_limits": _plain(tree.get("CategoryLimits")) if script.endswith(".BodyArmor") else None,
            "heal_curve": _curve(tree.get("_healProgress")),
            "tier_flags": tree["TierFlags"],
            "fields": {k: v for k, v in tree.items() if _is_scalar_field(k, v)},
            "pickup": _pickup(ex, reader, tree.get("PickupDropModel")),
            "throw_torque": _plain(tree.get("ThrowSettings")),
            "keycard_extra_weight": _keycard_extra_weight(ex, reader, tree.get("<KeycardGfx>k__BackingField")),
            "keycard_details": _keycard_details(ex, reader, tree.get("<Details>k__BackingField"), tree.get("<KeycardGfx>k__BackingField")),
            "firearm": _firearm(ex, reader, tree) if script == "InventorySystem.Items.Firearms.Firearm" else None,
            "throwable": _throwable(ex, reader, tree) if script.endswith(".ThrowableItem") else None,
        })
    return {"items": items}


def _scp914(ex, go):
    """Scp914Upgrader.TryGetProcessor uses the registered item's root component."""
    for component in go.m_Component:
        reader = component.component.deref()
        if reader.type.name != "MonoBehaviour":
            continue
        script = ex.script_name(reader)
        if script.startswith("Scp914.Processors."):
            return {"script": script, "fields": _plain(ex.typetree(reader, script) or {})}
    return None


def _curve(value):
    if not value:
        return None
    def number(v):
        if isinstance(v, float) and v in (float("inf"), -float("inf")):
            return "Infinity" if v > 0 else "-Infinity"
        return v
    return {"keys": [{k: number(key[k]) for k in ("time", "value", "inSlope", "outSlope", "weightedMode", "inWeight", "outWeight")}
                     for key in value["m_Curve"]],
            "pre_infinity": value["m_PreInfinity"], "post_infinity": value["m_PostInfinity"]}


def _plain(v):
    """Serialized values without object references."""
    if isinstance(v, dict):
        if set(v) == {"m_FileID", "m_PathID"}:
            return None
        return {k: p for k, p in ((k, _plain(x)) for k, x in v.items())
                if p is not None and p != {} and not k.startswith("m_")}
    if isinstance(v, list):
        return [p for p in (_plain(x) for x in v) if p is not None]
    if isinstance(v, float) and v in (float("inf"), float("-inf")):
        return "Infinity" if v > 0 else "-Infinity"
    return v


def _firearm(ex, reader, tree) -> dict:
    subcomponents = []
    events = []
    for ref in tree.get("<AllSubcomponents>k__BackingField") or []:
        sub = ex.pptr(reader, ref).deref()
        script = ex.script_name(sub)
        fields = ex.typetree(sub, script) or {}
        if script.endswith(".EventManagerModule"):
            for e in fields.get("Events") or []:
                clip = None
                if e["Clip"]["m_PathID"]:
                    c = ex.pptr(sub, e["Clip"]).deref().read()
                    clip = {"name": c.m_Name, "sample_rate": c.m_SampleRate,
                            "length": c.m_MuscleClip.m_StopTime - c.m_MuscleClip.m_StartTime}
                events.append({
                    "state": e["NameHash"],
                    "frame": e["Frame"],
                    "length_frames": e["LengthFrames"],
                    "clip": clip,
                    "calls": [
                        {"method": call["m_MethodName"], "int": call["m_Arguments"]["m_IntArgument"],
                         "mode": call["m_Mode"]}
                        for call in e["Action"]["m_PersistentCalls"]["m_Calls"]
                    ],
                })
            fields = {}
        plain = _plain(fields)
        if script.endswith(".ImpactEffectsModule"):
            # TracerPrefab (a component reference): its script, or None without tracers.
            def tracer(settings):
                ref = (settings or {}).get("TracerPrefab")
                if not ref or ref["m_PathID"] == 0:
                    return None
                return ex.script_name(ex.pptr(sub, ref).deref())
            plain["<BaseSettings>k__BackingField"]["tracer"] = tracer(fields.get("<BaseSettings>k__BackingField"))
            for o, raw in zip(plain["<AttachmentOverrides>k__BackingField"],
                              fields.get("<AttachmentOverrides>k__BackingField") or []):
                o["<Settings>k__BackingField"]["tracer"] = tracer(raw.get("<Settings>k__BackingField"))
        subcomponents.append({"script": script, "fields": plain})
    return {"subcomponents": subcomponents, "events": events}


def _is_scalar_field(key: str, value) -> bool:
    if key.startswith("m_") or key in ("ItemTypeId", "Category", "TierFlags"):
        return False
    if isinstance(value, list):
        return all(isinstance(v, (bool, int, float, str)) for v in value)
    return isinstance(value, (bool, int, float, str))


def _pickup(ex, owner, ref: dict | None) -> dict | None:
    if not ref or ref["m_PathID"] == 0:
        return None
    reader = ex.pptr(owner, ref).deref()
    go = reader.read().m_GameObject.read()
    asset_id = None
    for comp in go.m_Component:
        r = comp.component.deref()
        if r.type.name == "MonoBehaviour" and ex.script_name(r) == "Mirror.NetworkIdentity":
            asset_id = ex.typetree(r, "Mirror.NetworkIdentity")["_assetId"]
    tree = ex.typetree(reader, ex.script_name(reader))
    return {
        "script": ex.script_name(reader),
        "prefab": go.m_Name,
        "asset_id": asset_id,
        "fields": {k: v for k, v in tree.items() if _is_scalar_field(k, v)},
        "physics": _rigidbody(ex, go),
    }


def _rigidbody(ex, go) -> dict:
    """The server simulates a pickup as a sphere: the Rigidbody's mass and damping, and from the
    first collider of the object or its children its radius (a box's smallest half extent) and
    physic material."""
    out = {"mass": 1.0, "linear_damping": 0.0, "angular_damping": 0.05, "radius": 0.1,
           "bounciness": 0.0, "dynamic_friction": 0.6}
    found = False

    def walk(g):
        nonlocal found
        transform = None
        for comp in g.m_Component:
            r = comp.component.deref()
            kind = r.type.name
            if kind in ("Transform", "RectTransform"):
                transform = r.read()
            elif kind == "Rigidbody":
                body = r.read_typetree()
                out["mass"] = body.get("m_Mass", 1.0)
                out["linear_damping"] = body.get("m_LinearDamping", body.get("m_Drag", 0.0))
                out["angular_damping"] = body.get("m_AngularDamping", body.get("m_AngularDrag", 0.05))
            elif kind in ("SphereCollider", "CapsuleCollider", "BoxCollider") and not found:
                collider = r.read_typetree()
                if collider.get("m_IsTrigger"):
                    continue
                found = True
                if kind == "BoxCollider":
                    size = collider["m_Size"]
                    out["radius"] = min(abs(size["x"]), abs(size["y"]), abs(size["z"])) / 2
                else:
                    out["radius"] = collider["m_Radius"]
                material = collider.get("m_Material")
                if material and material["m_PathID"]:
                    m = ex.pptr(r, material).deref().read_typetree()
                    out["bounciness"] = m["m_Bounciness"]
                    out["dynamic_friction"] = m["m_DynamicFriction"]
        if transform is not None:
            for child in transform.m_Children:
                walk(child.read().m_GameObject.read())

    walk(go)
    return out


def _throwable(ex, owner, tree: dict) -> dict | None:
    ref = tree.get("Projectile")
    projectile = _pickup(ex, owner, ref)
    if not projectile or not projectile["script"].endswith((".ExplosionGrenade", ".FlashbangGrenade")):
        return None
    reader = ex.pptr(owner, ref).deref()
    fields = ex.typetree(reader, projectile["script"])
    for key in ("BlindingMask", "DetectionMask"):
        if key in fields:
            projectile["fields"][key] = fields[key]["m_Bits"]
    projectile["curves"] = {key: _curve(value) for key, value in fields.items()
                            if isinstance(value, dict) and "m_Curve" in value}
    # The world uses a swept sphere for the body: the projectile's own rigidbody and collider.
    projectile.update({k: projectile["physics"][k] for k in
                       ("radius", "bounciness", "dynamic_friction", "linear_damping", "angular_damping")})
    return {
        "projectile": projectile,
        "weak": _plain(tree["WeakThrowSettings"]),
        "full": _plain(tree["FullThrowSettings"]),
        "throw_time": tree["ThrowingAnimTime"],
        "cancel_time": tree["CancelAnimTime"],
        "pin_time": tree["_pinPullTime"],
        "remove_time": tree["_postThrownAnimationTime"],
    }


def _keycard_details(ex, owner, refs: list | None, gfx_ref=None) -> list[dict] | None:
    """`KeycardItem.Details`: each detail's script and serialized fields (levels of
    PredefinedPermsDetail give the keycard's door permissions)."""
    if refs is None:
        return None
    details = []
    for ref in refs:
        if not ref or ref["m_PathID"] == 0:
            continue
        reader = ex.pptr(owner, ref).deref()
        script = ex.script_name(reader)
        tree = ex.typetree(reader, script) or {}
        fields = {k: v for k, v in tree.items() if _is_scalar_field(k, v)}
        if script.endswith(".CustomRankDetail"):
            fields["rank_count"] = len(tree.get("_options") or [])
        if script.endswith(".CustomWearDetail") and gfx_ref and gfx_ref.get("m_PathID"):
            gfx = ex.pptr(owner, gfx_ref).deref()
            gfx_tree = ex.typetree(gfx, ex.script_name(gfx)) or {}
            fields["variant_count"] = len(gfx_tree.get("<ElementVariants>k__BackingField") or [])
        details.append({"script": script, "fields": fields})
    return details


def _keycard_extra_weight(ex, owner, ref: dict | None) -> float | None:
    """`KeycardGfx.ExtraWeight` of a keycard's graphics (keycard weight is 0.01 + this)."""
    if not ref or ref["m_PathID"] == 0:
        return None
    reader = ex.pptr(owner, ref).deref()
    return ex.typetree(reader, ex.script_name(reader))["<ExtraWeight>k__BackingField"]
