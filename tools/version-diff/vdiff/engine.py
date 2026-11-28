"""The diff engine: change records with severity and impact hints.

Severity levels:
  BREAKING  the wire protocol or a data contract the Rust code relies on changed
            (ids, hashes, payload steps, dirty-bit order, enum values, asset ids,
            subroutine order, custom writers)
  BEHAVIOR  gameplay-visible data changed (balance fields, spawnpoints, colliders,
            room metadata) without changing the wire format
  INFO      additive or cosmetic changes (new elements, renamed metadata)
  NOISE     unstable metadata differences ignored by default (path-id room keys,
            record order, typetree failure counters)
"""

from __future__ import annotations

from dataclasses import dataclass, field, asdict
from typing import Any
import json

SEVERITIES = ("BREAKING", "BEHAVIOR", "INFO", "NOISE")


@dataclass
class Change:
    kind: str  # added / removed / changed / reordered
    area: str  # messages / rpc / syncvars / enums / ...
    name: str
    old: Any = None
    new: Any = None
    severity: str = "INFO"
    detail: str = ""
    rust_modules: list[str] = field(default_factory=list)
    retest: list[str] = field(default_factory=list)

    def to_dict(self) -> dict:
        return asdict(self)


# Which Rust crates/modules a change area touches, and which test suites to rerun.
IMPACT = {
    "messages": (
        ["crates/mirror-proto", "crates/sl-proto", "crates/sl-game", "crates/slrusted/src/main.rs"],
        ["cargo test -p mirror-proto", "cargo test -p sl-game", "cargo test -p slrusted"],
    ),
    "rpc": (
        ["crates/sl-game (module owning the RPC)", "crates/slrusted/src/main.rs"],
        ["cargo test -p mirror-proto --test schema_hashes", "cargo test -p sl-game"],
    ),
    "behaviours": (
        ["crates/sl-proto/src/templates.rs", "crates/sl-game/src/objects.rs"],
        ["cargo test -p sl-proto", "cargo test -p sl-game --test player_oracle"],
    ),
    "syncvars": (
        ["crates/sl-proto/src/templates.rs", "crates/sl-game (module writing the SyncVar)"],
        ["cargo test -p sl-proto", "cargo test -p sl-game --test player_oracle"],
    ),
    "syncobjects": (
        ["crates/mirror-proto/src/component.rs", "crates/sl-game"],
        ["cargo test -p mirror-proto", "cargo test -p sl-game"],
    ),
    "serializers": (
        ["crates/sl-proto/src/values.rs", "crates/mirror-proto/src/buffer.rs"],
        ["cargo test -p mirror-proto --test game_mirror", "cargo test -p sl-proto"],
    ),
    "enums": (
        ["crates/sl-game/src/roles.rs", "crates/sl-game/src/inventory.rs", "crates/sl-game/src/damage.rs"],
        ["cargo test -p sl-game", "cargo test -p sl-world"],
    ),
    "items": (
        ["crates/sl-world", "crates/sl-game/src/inventory.rs", "crates/sl-game/src/firearms"],
        ["cargo test -p sl-world", "cargo test -p sl-game --test inventory --test firearms"],
    ),
    "roles": (
        ["crates/sl-game/src/roles.rs", "crates/sl-game/src/spawnpoints.rs", "crates/sl-game/src/scp_spawner.rs"],
        ["cargo test -p sl-game --test round_lifecycle --test scp173"],
    ),
    "subroutines": (
        ["crates/sl-game/src/subroutines.rs", "crates/sl-game/src/scp173.rs (and the SCP's module)"],
        ["cargo test -p sl-game --test scp173"],
    ),
    "status_effects": (
        ["crates/sl-game/src/effects.rs"],
        ["cargo test -p sl-game --test cola --test medicines"],
    ),
    "prefabs": (
        ["crates/sl-proto/src/templates.rs", "crates/sl-game/src/objects.rs", "crates/sl-mapgen"],
        ["cargo test -p sl-proto", "cargo test -p sl-mapgen", "cargo test -p sl-game --test map_oracle"],
    ),
    "scene": (
        ["crates/sl-game/src/objects.rs", "crates/slrusted/src/main.rs"],
        ["cargo test -p sl-game --test player_oracle", "cargo test -p slrusted"],
    ),
    "mapgen": (
        ["crates/sl-mapgen"],
        ["cargo test -p sl-mapgen", "cargo test -p sl-game --test map_oracle"],
    ),
    "colliders": (
        ["crates/sl-physics", "crates/sl-game/src/collision.rs"],
        ["cargo test -p sl-physics", "cargo test -p sl-game --test collision --test door_physics"],
    ),
    "animations": (
        ["crates/sl-game/src/firearms", "crates/sl-game/src/doors.rs", "crates/sl-game/src/lockers.rs"],
        ["cargo test -p sl-game"],
    ),
    "balance": (
        ["crates/sl-game (the affected mechanic)"],
        ["cargo test -p sl-game"],
    ),
    "metadata": ([], []),
}


def impact(area: str) -> tuple[list[str], list[str]]:
    return IMPACT.get(area, ([], []))


def _mk(kind: str, area: str, name: str, old: Any, new: Any, severity: str, detail: str = "") -> Change:
    mods, tests = impact(area)
    return Change(kind, area, name, old, new, severity, detail, list(mods), list(tests))


def _short(s: str) -> str:
    return s.rsplit(".", 1)[-1]


# ---- schema sections ---------------------------------------------------------------------------


def diff_messages(old: dict, new: dict) -> list[Change]:
    out: list[Change] = []
    om = {m["name"]: m for m in old.get("messages", []) if "name" in m}
    nm = {m["name"]: m for m in new.get("messages", []) if "name" in m}
    for name in sorted(set(om) - set(nm)):
        out.append(_mk("removed", "messages", name, om[name].get("id"), None, "BREAKING",
                       "message id no longer exists; a client sending it desyncs"))
    for name in sorted(set(nm) - set(om)):
        out.append(_mk("added", "messages", name, None, nm[name].get("id"), "INFO",
                       "new message; register and decide handling"))
    # id reuse under a different name is the worst case
    old_ids = {m.get("id"): n for n, m in om.items()}
    new_ids = {m.get("id"): n for n, m in nm.items()}
    for mid in sorted(set(old_ids) & set(new_ids)):
        if old_ids[mid] != new_ids[mid]:
            out.append(_mk("changed", "messages", f"id {mid}", old_ids[mid], new_ids[mid], "BREAKING",
                           "message id reused by a different type"))
    for name in sorted(set(om) & set(nm)):
        o, n = om[name], nm[name]
        if o.get("id") != n.get("id"):
            out.append(_mk("changed", "messages", name, o.get("id"), n.get("id"), "BREAKING",
                           "message id changed (type renamed?)"))
        of, nf = o.get("fields", []), n.get("fields", [])
        if of != nf:
            out.append(_mk("changed", "messages", name, of, nf, "BREAKING", "payload fields changed"))
        os_, ns_ = o.get("write_steps"), n.get("write_steps")
        if os_ != ns_:
            out.append(_mk("changed", "messages", name, os_, ns_, "BREAKING",
                           "serialization steps changed"))
        if o.get("writer") != n.get("writer"):
            out.append(_mk("changed", "messages", name, o.get("writer"), n.get("writer"), "BREAKING",
                           "message writer changed"))
    return out


def diff_remote_calls(old: dict, new: dict) -> list[Change]:
    out: list[Change] = []

    def calls(schema: dict) -> dict[str, dict]:
        return {
            rc["signature"]: dict(rc, behaviour=b["name"])
            for b in schema.get("behaviours", [])
            for rc in b.get("remote_calls", [])
            if "signature" in rc
        }

    oc, nc = calls(old), calls(new)
    for sig in sorted(set(oc) - set(nc)):
        out.append(_mk("removed", "rpc", sig, oc[sig].get("hash"), None, "BREAKING",
                       f"{oc[sig].get('kind')} no longer registered"))
    for sig in sorted(set(nc) - set(oc)):
        out.append(_mk("added", "rpc", sig, None, nc[sig].get("hash"), "INFO",
                       f"new {nc[sig].get('kind')}"))
    old_hashes = {r.get("hash"): s for s, r in oc.items()}
    new_hashes = {r.get("hash"): s for s, r in nc.items()}
    for h in sorted(set(old_hashes) & set(new_hashes)):
        if old_hashes[h] != new_hashes[h]:
            out.append(_mk("changed", "rpc", f"hash {h}", old_hashes[h], new_hashes[h], "BREAKING",
                           "RPC hash reused by a different signature"))
    for sig in sorted(set(oc) & set(nc)):
        o, n = oc[sig], nc[sig]
        if o.get("hash") != n.get("hash"):
            out.append(_mk("changed", "rpc", sig, o.get("hash"), n.get("hash"), "BREAKING",
                           "hash changed (signature text changed?)"))
        if o.get("kind") != n.get("kind"):
            out.append(_mk("changed", "rpc", sig, o.get("kind"), n.get("kind"), "BREAKING",
                           "RPC kind changed"))
        if o.get("requires_authority") != n.get("requires_authority"):
            out.append(_mk("changed", "rpc", sig, o.get("requires_authority"), n.get("requires_authority"),
                           "BEHAVIOR", "authority requirement changed"))
        if o.get("behaviour") != n.get("behaviour"):
            out.append(_mk("changed", "rpc", sig, o.get("behaviour"), n.get("behaviour"), "BEHAVIOR",
                           "moved to another behaviour (component index changes)"))
    return out


def diff_behaviours(old: dict, new: dict) -> list[Change]:
    out: list[Change] = []
    ob = {b["name"]: b for b in old.get("behaviours", []) if "name" in b}
    nb = {b["name"]: b for b in new.get("behaviours", []) if "name" in b}
    for name in sorted(set(ob) - set(nb)):
        out.append(_mk("removed", "behaviours", name, None, None, "BREAKING",
                       "NetworkBehaviour removed; prefabs referencing it fail to build"))
    for name in sorted(set(nb) - set(ob)):
        out.append(_mk("added", "behaviours", name, None, None, "INFO"))
    from .load import hierarchy

    for name in sorted(set(ob) & set(nb)):
        o, n = ob[name], nb[name]
        if o.get("base") != n.get("base"):
            out.append(_mk("changed", "behaviours", name, o.get("base"), n.get("base"), "BREAKING",
                           "base class changed: SyncVar levels and component layout shift"))
        if o.get("overrides_on_serialize") != n.get("overrides_on_serialize"):
            out.append(_mk("changed", "behaviours", name, o.get("overrides_on_serialize"),
                           n.get("overrides_on_serialize"), "BREAKING", "custom OnSerialize appeared/disappeared"))
        # SyncVar layout through the whole hierarchy (order matters, not just membership)
        def layout(schema: dict) -> list[tuple[str, str, int, str | None]]:
            return [
                (cls["name"], sv["name"], sv.get("dirty_bit", 0), sv.get("type"))
                for cls in hierarchy(schema, name)
                for sv in cls.get("sync_vars", [])
            ]

        ol, nl = layout(old), layout(new)
        if ol != nl:
            # only report on the owning behaviour to avoid duplicate rows per subclass
            own_o = [(sv["name"], sv.get("dirty_bit"), sv.get("type")) for sv in o.get("sync_vars", [])]
            own_n = [(sv["name"], sv.get("dirty_bit"), sv.get("type")) for sv in n.get("sync_vars", [])]
            if own_o != own_n:
                out.append(_mk("changed", "syncvars", name, own_o, own_n, "BREAKING",
                               "SyncVar set/order/type/dirty bits changed"))
            elif [(a, b) for a, b, _, _ in ol] != [(a, b) for a, b, _, _ in nl]:
                out.append(_mk("reordered", "syncvars", name,
                               [f"{a}.{b}" for a, b, _, _ in ol], [f"{a}.{b}" for a, b, _, _ in nl],
                               "BREAKING", "inherited SyncVar order changed"))
        old_hooks = [(sv["name"], sv.get("hook")) for sv in o.get("sync_vars", [])]
        new_hooks = [(sv["name"], sv.get("hook")) for sv in n.get("sync_vars", [])]
        if old_hooks != new_hooks and [x[0] for x in old_hooks] == [x[0] for x in new_hooks]:
            out.append(_mk("changed", "syncvars", name + " hooks", old_hooks, new_hooks, "BEHAVIOR",
                           "SyncVar hook changed"))
        o_so = [(s["name"], s.get("type")) for s in o.get("sync_objects", [])]
        n_so = [(s["name"], s.get("type")) for s in n.get("sync_objects", [])]
        if o_so != n_so:
            out.append(_mk("changed", "syncobjects", name, o_so, n_so, "BREAKING",
                           "SyncObject set/order changed"))
    return out


def diff_serializers(old: dict, new: dict) -> list[Change]:
    out: list[Change] = []
    ow, nw = old.get("writers", {}), new.get("writers", {})
    for ty in sorted(set(ow) - set(nw)):
        out.append(_mk("removed", "serializers", ty, ow[ty], None, "BREAKING", "writer removed"))
    for ty in sorted(set(nw) - set(ow)):
        out.append(_mk("added", "serializers", ty, None, nw[ty], "INFO", "new writer"))
    for ty in sorted(set(ow) & set(nw)):
        if ow[ty] != nw[ty]:
            out.append(_mk("changed", "serializers", ty, ow[ty], nw[ty], "BREAKING",
                           "writer implementation changed"))
    og, ng = old.get("generated_writers", {}), new.get("generated_writers", {})
    for ty in sorted(set(og) & set(ng)):
        if og[ty] != ng[ty]:
            out.append(_mk("changed", "serializers", ty, og[ty], ng[ty], "BREAKING",
                           "generated write steps changed (custom type serialization)"))
    for ty in sorted(set(og) - set(ng)):
        out.append(_mk("removed", "serializers", ty, "generated", None, "BREAKING",
                       "generated writer removed"))
    for ty in sorted(set(ng) - set(og)):
        out.append(_mk("added", "serializers", ty, None, "generated", "INFO"))
    old_readers, new_readers = old.get("readers", {}), new.get("readers", {})
    for ty in sorted(set(old_readers) - set(new_readers)):
        out.append(_mk("removed", "serializers", ty + " reader", old_readers[ty], None, "BREAKING", "reader removed"))
    for ty in sorted(set(new_readers) - set(old_readers)):
        out.append(_mk("added", "serializers", ty + " reader", None, new_readers[ty], "INFO", "new reader"))
    for ty in sorted(set(old_readers) & set(new_readers)):
        if old_readers[ty] != new_readers[ty]:
            out.append(_mk("changed", "serializers", ty + " reader", old_readers[ty], new_readers[ty], "BREAKING", "reader changed"))
    return out


def diff_enums(old: dict, new: dict) -> list[Change]:
    out: list[Change] = []
    oe = {e["name"]: e for e in old.get("enums", []) if "name" in e}
    ne = {e["name"]: e for e in new.get("enums", []) if "name" in e}
    for name in sorted(set(oe) - set(ne)):
        out.append(_mk("removed", "enums", name, None, None, "BREAKING", "enum removed"))
    for name in sorted(set(ne) - set(oe)):
        out.append(_mk("added", "enums", name, None, None, "INFO"))
    for name in sorted(set(oe) & set(ne)):
        if oe[name].get("underlying") != ne[name].get("underlying"):
            out.append(_mk("changed", "enums", name + " underlying", oe[name].get("underlying"), ne[name].get("underlying"), "BREAKING", "enum underlying type changed"))
        ov = {v["name"]: v["value"] for v in oe[name].get("values", [])}
        nv = {v["name"]: v["value"] for v in ne[name].get("values", [])}
        for vn in sorted(set(ov) - set(nv)):
            out.append(_mk("removed", "enums", f"{name}.{vn}", ov[vn], None, "BREAKING",
                           "enum member removed"))
        for vn in sorted(set(nv) - set(ov)):
            out.append(_mk("added", "enums", f"{name}.{vn}", None, nv[vn], "INFO",
                           "enum member added"))
        for vn in sorted(set(ov) & set(nv)):
            if ov[vn] != nv[vn]:
                out.append(_mk("changed", "enums", f"{name}.{vn}", ov[vn], nv[vn], "BREAKING",
                               "enum numeric value changed"))
    return out


def diff_status_effects(old: dict, new: dict) -> list[Change]:
    out: list[Change] = []
    oe, ne = old.get("status_effects", {}), new.get("status_effects", {})
    for name in sorted(set(oe) - set(ne)):
        out.append(_mk("removed", "status_effects", name, None, None, "BREAKING"))
    for name in sorted(set(ne) - set(oe)):
        out.append(_mk("added", "status_effects", name, None, None, "INFO"))
    for name in sorted(set(oe) & set(ne)):
        if oe[name] != ne[name]:
            out.append(_mk("changed", "status_effects", name, oe[name], ne[name], "BEHAVIOR",
                           "holiday settings changed"))
    return out


# ---- world sections ----------------------------------------------------------------------------


def diff_items(old: dict | None, new: dict | None) -> list[Change]:
    out: list[Change] = []
    oi = {i.get("item_type"): i for i in (old or {}).get("items", [])}
    ni = {i.get("item_type"): i for i in (new or {}).get("items", [])}
    for t in sorted(set(oi) - set(ni), key=lambda x: (x is None, x)):
        out.append(_mk("removed", "items", f"ItemType {t} ({oi[t].get('script')})", oi[t].get("script"), None,
                       "BREAKING", "item removed"))
    for t in sorted(set(ni) - set(oi), key=lambda x: (x is None, x)):
        out.append(_mk("added", "items", f"ItemType {t} ({ni[t].get('script')})", None, ni[t].get("script"),
                       "INFO", "new item"))
    balance_fields = ("fields", "radio_ranges", "armor_ammo_limits", "armor_category_limits",
                      "heal_curve", "deterioration", "throw_torque", "keycard_extra_weight")
    for t in sorted(set(oi) & set(ni), key=lambda x: (x is None, x)):
        o, n = oi[t], ni[t]
        label = f"ItemType {t} ({n.get('script')})"
        if o.get("script") != n.get("script"):
            out.append(_mk("changed", "items", label, o.get("script"), n.get("script"), "BREAKING",
                           "item class changed"))
        if o.get("category") != n.get("category"):
            out.append(_mk("changed", "items", label, o.get("category"), n.get("category"), "BREAKING",
                           "item category changed"))
        op, np_ = o.get("pickup") or {}, n.get("pickup") or {}
        if op.get("asset_id") != np_.get("asset_id"):
            out.append(_mk("changed", "items", label + " pickup assetId", op.get("asset_id"), np_.get("asset_id"),
                           "BREAKING", "pickup prefab assetId changed"))
        for f in balance_fields:
            if o.get(f) != n.get(f):
                out.append(_mk("changed", "balance", f"{label}.{f}", o.get(f), n.get(f), "BEHAVIOR",
                               "item balance field changed"))
        for f in ("throwable", "scp914", "subcomponents", "keycard_details", "tier_flags"):
            if o.get(f) != n.get(f):
                out.append(_mk("changed", "balance", f"{label}.{f}", "<changed>", "<changed>", "BEHAVIOR",
                               f"{f} settings changed"))
        old_firearm, new_firearm = o.get("firearm") or {}, n.get("firearm") or {}
        for f in ("animator", "events", "affected_layers"):
            if old_firearm.get(f) != new_firearm.get(f):
                out.append(_mk("changed", "animations", f"{label}.firearm.{f}", "<changed>", "<changed>", "BEHAVIOR", f"firearm {f} changed"))
        for f in sorted((set(old_firearm) | set(new_firearm)) - {"animator", "events", "affected_layers"}):
            if old_firearm.get(f) != new_firearm.get(f):
                out.append(_mk("changed", "balance", f"{label}.firearm.{f}", "<changed>", "<changed>", "BEHAVIOR", "firearm setting changed"))
    return out


def diff_roles(old: list | None, new: list | None) -> list[Change]:
    out: list[Change] = []

    def key(r: dict) -> tuple:
        return (r.get("role"), r.get("script"), r.get("object"))

    orl = {key(r): r for r in old or []}
    nrl = {key(r): r for r in new or []}
    # role presence by role id (variants share an id)
    o_ids = {r.get("role") for r in old or []}
    n_ids = {r.get("role") for r in new or []}
    for rid in sorted(o_ids - n_ids, key=lambda x: (x is None, x)):
        out.append(_mk("removed", "roles", f"RoleTypeId {rid}", None, None, "BREAKING", "role removed"))
    for rid in sorted(n_ids - o_ids, key=lambda x: (x is None, x)):
        out.append(_mk("added", "roles", f"RoleTypeId {rid}", None, None, "INFO", "new role"))
    for k in sorted(set(orl) & set(nrl), key=str):
        o, n = orl[k], nrl[k]
        label = f"role {k[0]} {k[2] or k[1]}"
        for f in ("team", "max_health", "armor_efficacy", "hume_shield", "movement", "ragdoll", "spawnpoint_handler"):
            if o.get(f) != n.get(f):
                sev = "BREAKING" if f in ("team", "ragdoll") else "BEHAVIOR"
                out.append(_mk("changed", "roles" if sev == "BREAKING" else "balance",
                               f"{label}.{f}", "<changed>", "<changed>", sev, f"{f} changed"))
        os_ = [s.get("script") for s in o.get("subroutines", []) or []]
        ns_ = [s.get("script") for s in n.get("subroutines", []) or []]
        if os_ != ns_:
            out.append(_mk("reordered" if sorted(os_) == sorted(ns_) else "changed",
                           "subroutines", label, os_, ns_, "BREAKING",
                           "SubroutineManagerModule.AllSubroutines order/content changed: SyncIndex shifts"))
        else:
            for i, (so, sn) in enumerate(zip(o.get("subroutines", []) or [], n.get("subroutines", []) or [])):
                if so.get("fields") != sn.get("fields"):
                    out.append(_mk("changed", "balance", f"{label} subroutine[{i + 1}] {so.get('script')}",
                                   "<changed>", "<changed>", "BEHAVIOR", "subroutine settings changed"))
    for k in sorted(set(orl) - set(nrl), key=str):
        if k[0] in n_ids:
            out.append(_mk("removed", "roles", f"role variant {k}", None, None, "BEHAVIOR",
                           "role prefab variant removed"))
    for k in sorted(set(nrl) - set(orl), key=str):
        if k[0] in o_ids:
            out.append(_mk("added", "roles", f"role variant {k}", None, None, "INFO"))
    return out


def diff_identities(old: dict | None, new: dict | None) -> list[Change]:
    out: list[Change] = []
    from .load import identities_by_asset

    for section in ("prefabs", "scene"):
        oa = identities_by_asset(old or {}, section)
        na = identities_by_asset(new or {}, section)
        area = "prefabs" if section == "prefabs" else "scene"
        # scene objects are keyed by sceneId, not assetId
        if section == "scene":
            oa = {o.get("scene_id"): o for o in (old or {}).get("scene", [])}
            na = {o.get("scene_id"): o for o in (new or {}).get("scene", [])}
        for aid in sorted(set(oa) - set(na), key=str):
            out.append(_mk("removed", area, f"{oa[aid].get('object')} ({aid})", aid, None, "BREAKING",
                           "assetId/sceneId no longer present"))
        for aid in sorted(set(na) - set(oa), key=str):
            out.append(_mk("added", area, f"{na[aid].get('object')} ({aid})", None, aid, "INFO"))
        for aid in sorted(set(oa) & set(na), key=str):
            o, n = oa[aid], na[aid]
            label = f"{n.get('object')} ({aid})"
            if o.get("object") != n.get("object"):
                out.append(_mk("changed", area, label, o.get("object"), n.get("object"), "INFO",
                               "prefab renamed (assetId stable)"))
            if section == "prefabs" and o.get("scene_id") != n.get("scene_id"):
                out.append(_mk("changed", area, label + " sceneId", o.get("scene_id"), n.get("scene_id"), "BREAKING"))
            ob = [b.get("script") for b in o.get("behaviours", [])]
            nb = [b.get("script") for b in n.get("behaviours", [])]
            if ob != nb:
                out.append(_mk("changed", area, label + " components", ob, nb, "BREAKING",
                               "component list/order changed (component indexes shift)"))
            else:
                for bo, bn in zip(o.get("behaviours", []), n.get("behaviours", [])):
                    if bo.get("sync_vars") != bn.get("sync_vars"):
                        out.append(_mk("changed", "balance", f"{label} {bo.get('script')} initial SyncVars",
                                       "<changed>", "<changed>", "BEHAVIOR",
                                       "serialized initial state changed"))
                    for field in ("sync_direction", "sync_mode", "sync_interval", "enabled", "settings"):
                        if bo.get(field) != bn.get(field):
                            severity = "BREAKING" if field in ("sync_direction", "sync_mode") else "BEHAVIOR"
                            out.append(_mk("changed", area if severity == "BREAKING" else "balance",
                                           f"{label} {bo.get('script')} {field}", "<changed>", "<changed>",
                                           severity, "component synchronization/settings changed"))
                    for field in ("door", "blast"):
                        old_setting, new_setting = bo.get(field) or {}, bn.get(field) or {}
                        if old_setting.get("animation") != new_setting.get("animation"):
                            out.append(_mk("changed", "animations", f"{label} {bo.get('script')} {field}.animation",
                                           "<changed>", "<changed>", "BEHAVIOR", "door animation changed"))
            for f in ("local_scale", "local_position", "local_rotation"):
                if o.get(f) != n.get(f):
                    out.append(_mk("changed", "balance", f"{label}.{f}", o.get(f), n.get(f), "BEHAVIOR",
                                   "spawn transform changed"))
    # nested identities keyed by (root, path)
    on = {(x.get("root"), x.get("path")): x for x in (old or {}).get("nested", [])}
    nn = {(x.get("root"), x.get("path")): x for x in (new or {}).get("nested", [])}
    for k in sorted(set(on) - set(nn), key=str):
        out.append(_mk("removed", "prefabs", f"nested {k[0]}/{k[1]}", on[k].get("asset_id"), None, "BREAKING"))
    for k in sorted(set(nn) - set(on), key=str):
        out.append(_mk("added", "prefabs", f"nested {k[0]}/{k[1]}", None, nn[k].get("asset_id"), "INFO"))
    for k in sorted(set(on) & set(nn), key=str):
        o, n = on[k], nn[k]
        if o.get("asset_id") != n.get("asset_id"):
            out.append(_mk("changed", "prefabs", f"nested {k[0]}/{k[1]} assetId",
                           o.get("asset_id"), n.get("asset_id"), "BREAKING"))
    return out


def diff_mapgen(old: dict | None, new: dict | None) -> list[Change]:
    out: list[Change] = []
    from .load import room_key_index

    orooms, nrooms = room_key_index(old or {}), room_key_index(new or {})
    def label(index: tuple[str, str]) -> str:
        return index[1] if index[0] == "prefab" else "path:" + index[1]

    for index in sorted(set(orooms) - set(nrooms)):
        name = label(index)
        out.append(_mk("removed", "mapgen", f"room {name}", None, None, "BREAKING", "room prefab removed"))
    for index in sorted(set(nrooms) - set(orooms)):
        name = label(index)
        out.append(_mk("added", "mapgen", f"room {name}", None, None, "INFO", "new room prefab"))
    metadata = ("name", "shape", "zone", "min_amount", "max_amount", "chance_multiplier",
                "adjacent_chance_multiplier", "first_chance_multiplier", "special_room", "holiday_variants")
    spawnpoints = ("connector_spawnpoints", "structure_spawnpoints", "item_spawnpoints",
                   "hazard_spawnpoints", "door_nametags", "lockers")
    for index in sorted(set(orooms) & set(nrooms)):
        name = label(index)
        ok, o = orooms[index]
        nk, n = nrooms[index]
        if ok != nk:
            out.append(_mk("changed", "metadata", f"room {name} path-id key", ok, nk, "NOISE",
                           "extraction-run specific key; matched by prefab name"))
        for f in metadata:
            if o.get(f) != n.get(f):
                out.append(_mk("changed", "mapgen", f"room {name}.{f}", o.get(f), n.get(f), "BEHAVIOR",
                               "room metadata changed"))
        for f in spawnpoints:
            if o.get(f) != n.get(f):
                out.append(_mk("changed", "mapgen", f"room {name}.{f}", "<changed>", "<changed>", "BEHAVIOR",
                               "spawnpoints changed"))
        oi = [(i.get("path"), i.get("local_position"), i.get("local_rotation"), i.get("local_scale"))
              for i in o.get("identities", [])]
        ni = [(i.get("path"), i.get("local_position"), i.get("local_rotation"), i.get("local_scale"))
              for i in n.get("identities", [])]
        if oi != ni:
            out.append(_mk("changed", "mapgen", f"room {name}.identities", "<changed>", "<changed>", "BEHAVIOR",
                           "networked objects inside the room changed"))
        if o.get("renderer_bounds") != n.get("renderer_bounds"):
            out.append(_mk("changed", "mapgen", f"room {name}.renderer_bounds", "<changed>", "<changed>",
                           "BEHAVIOR", "room bounds changed"))
    # generators / pair definitions / connectors / structures / item scenarios
    for section in ("generators", "pair_definitions", "connectors", "structures", "item_scenarios"):
        ov, nv = (old or {}).get(section), (new or {}).get(section)
        if ov != nv:
            out.append(_mk("changed", "mapgen", section, "<changed>", "<changed>", "BEHAVIOR",
                           f"{section} changed"))
    return out


def _round_floats(v: Any, digits: int = 4) -> Any:
    if isinstance(v, float):
        return round(v, digits)
    if isinstance(v, list):
        return [_round_floats(x, digits) for x in v]
    if isinstance(v, dict):
        return {k: _round_floats(x, digits) for k, x in v.items()}
    return v


def diff_colliders(old: dict | None, new: dict | None, old_mapgen: dict | None = None,
                   new_mapgen: dict | None = None) -> list[Change]:
    out: list[Change] = []
    o, n = old or {}, new or {}
    if o.get("layers") != n.get("layers"):
        out.append(_mk("changed", "colliders", "layers", o.get("layers"), n.get("layers"), "BREAKING",
                       "physics layer names changed"))
    if o.get("collision_matrix") != n.get("collision_matrix"):
        out.append(_mk("changed", "colliders", "collision_matrix", "<changed>", "<changed>", "BREAKING",
                       "layer collision matrix changed"))
    # prefab collider sets, keyed by prefab name where possible (room: keys are unstable)
    def by_prefab(colliders: dict, mapgen: dict | None) -> dict[str, list]:
        outd: dict[str, list] = {}
        rooms = (mapgen or {}).get("rooms") or {}
        names = [v.get("prefab") for v in rooms.values() if isinstance(v, dict) and v.get("prefab")]
        for key, cols in (colliders.get("prefabs") or {}).items():
            name = key
            if key.startswith("room:"):
                room = rooms.get(key[len("room:"):]) or {}
                prefab = room.get("prefab") if isinstance(room, dict) else None
                if prefab and names.count(prefab) == 1:
                    name = "room-prefab:" + prefab
            outd.setdefault(name, []).extend(cols or [])
        return outd

    op, np_ = by_prefab(o, old_mapgen), by_prefab(n, new_mapgen)
    for name in sorted(set(op) - set(np_)):
        out.append(_mk("removed", "colliders", name, len(op[name]), None, "BEHAVIOR", "colliders removed"))
    for name in sorted(set(np_) - set(op)):
        out.append(_mk("added", "colliders", name, None, len(np_[name]), "INFO"))
    for name in sorted(set(op) & set(np_)):
        def sig(cols: list) -> list:
            # Preserve every extracted shape field (including radius, height, mesh and terrain).
            return sorted(json.dumps(_round_floats(c), sort_keys=True, ensure_ascii=False) for c in cols)

        if sig(op[name]) != sig(np_[name]):
            out.append(_mk("changed", "colliders", name, len(op[name]), len(np_[name]), "BEHAVIOR",
                           "collider geometry changed"))
    # Shared meshes are a list indexed by collider `mesh` fields: order changes shift every
    # referencing collider, so compare both the content set and the order.
    def mesh_sig(m: dict) -> str:
        return json.dumps((m.get("vertices"), m.get("indices")), sort_keys=True, ensure_ascii=False)

    om = [mesh_sig(m) for m in o.get("meshes") or [] if isinstance(m, dict)]
    nm = [mesh_sig(m) for m in n.get("meshes") or [] if isinstance(m, dict)]
    if om != nm:
        if sorted(om) == sorted(nm):
            out.append(_mk("reordered", "colliders", "meshes", len(om), len(nm), "BREAKING",
                           "shared mesh order changed: collider mesh indexes shift"))
        else:
            from collections import Counter

            added = sum((Counter(nm) - Counter(om)).values())
            removed = sum((Counter(om) - Counter(nm)).values())
            out.append(_mk("changed", "colliders", "meshes", len(om), len(nm), "BEHAVIOR",
                           f"shared mesh content changed ({added} added, {removed} removed)"))
    ot = [_round_floats(t) for t in o.get("terrains") or []]
    nt = [_round_floats(t) for t in n.get("terrains") or []]
    if ot != nt:
        out.append(_mk("changed", "colliders", "terrains", "<changed>", "<changed>", "BEHAVIOR"))
    od, nd = o.get("dynamics") or {}, n.get("dynamics") or {}
    for f in ("gravity", "fixed_step", "contact_settings"):
        if od.get(f) != nd.get(f):
            out.append(_mk("changed", "balance", f"dynamics.{f}", od.get(f), nd.get(f), "BEHAVIOR",
                           "physics simulation setting changed"))
    return out


def diff_locker_animations(old: dict, new: dict) -> list[Change]:
    def grouped(data: dict) -> dict[tuple, list]:
        result: dict[tuple, list] = {}
        for entry in data.get("prefabs", []) or []:
            if isinstance(entry, dict):
                result.setdefault((entry.get("file"), entry.get("object")), []).append(entry)
        return {key: sorted((json.dumps(x, sort_keys=True, ensure_ascii=False) for x in entries))
                for key, entries in result.items()}
    old_entries, new_entries = grouped(old), grouped(new)
    out = []
    for key in sorted(set(old_entries) | set(new_entries), key=str):
        if old_entries.get(key) != new_entries.get(key):
            out.append(_mk("changed", "animations", f"locker {key}", "<changed>", "<changed>", "BEHAVIOR", "locker animation data changed"))
    if old.get("conflicts") != new.get("conflicts"):
        out.append(_mk("changed", "animations", "locker animation conflicts", "<changed>", "<changed>", "BEHAVIOR", "extractor conflicts changed"))
    return out


def diff_manifest(old: dict | None, new: dict | None) -> list[Change]:
    out: list[Change] = []
    o, n = old or {}, new or {}
    if o.get("unity_version") != n.get("unity_version"):
        out.append(_mk("changed", "metadata", "unity_version", o.get("unity_version"), n.get("unity_version"),
                       "BEHAVIOR", "Unity version changed"))
    if o.get("build_scenes") != n.get("build_scenes"):
        out.append(_mk("changed", "scene", "build_scenes", o.get("build_scenes"), n.get("build_scenes"),
                       "BREAKING", "scene list/order changed (scene file indexes shift)"))
    if o.get("typetree_failures") != n.get("typetree_failures"):
        out.append(_mk("changed", "metadata", "typetree_failures", o.get("typetree_failures"),
                       n.get("typetree_failures"), "NOISE", "extractor failure counters"))
    return out


def diff_exports(old, new) -> list[Change]:
    """Full comparison; missing sections degrade to warnings handled by the caller."""
    out: list[Change] = []
    if old.schema and new.schema:
        out += diff_messages(old.schema, new.schema)
        out += diff_remote_calls(old.schema, new.schema)
        out += diff_behaviours(old.schema, new.schema)
        out += diff_serializers(old.schema, new.schema)
        out += diff_enums(old.schema, new.schema)
        out += diff_status_effects(old.schema, new.schema)
    if old.items is not None and new.items is not None:
        out += diff_items(old.items, new.items)
    if old.roles is not None and new.roles is not None:
        out += diff_roles(old.roles, new.roles)
    if old.identities is not None and new.identities is not None:
        out += diff_identities(old.identities, new.identities)
    if old.mapgen is not None and new.mapgen is not None:
        out += diff_mapgen(old.mapgen, new.mapgen)
    if old.colliders is not None and new.colliders is not None:
        out += diff_colliders(old.colliders, new.colliders, old.mapgen, new.mapgen)
    if old.locker_anim is not None and new.locker_anim is not None:
        out += diff_locker_animations(old.locker_anim, new.locker_anim)
    if old.manifest is not None and new.manifest is not None:
        out += diff_manifest(old.manifest, new.manifest)
    return out


def summarize(changes: list[Change], include_noise: bool = False) -> dict:
    shown = [c for c in changes if include_noise or c.severity != "NOISE"]
    counts = {s: sum(1 for c in shown if c.severity == s) for s in SEVERITIES}
    return {
        "counts": counts,
        "breaking": [c.to_dict() for c in shown if c.severity == "BREAKING"],
        "behavior": [c.to_dict() for c in shown if c.severity == "BEHAVIOR"],
        "info": [c.to_dict() for c in shown if c.severity == "INFO"],
        "noise": [c.to_dict() for c in changes if c.severity == "NOISE"] if include_noise else [],
    }
