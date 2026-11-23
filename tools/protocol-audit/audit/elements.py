"""Builds the coverage elements from the extracted data plus the Rust index.

Every element carries its original name, category, id/hash, serialization format and a source
reference. Rust evidence is matched conservatively (see rustscan); what cannot be matched stays
UNKNOWN or NOT_IMPLEMENTED, never IMPLEMENTED.
"""

from __future__ import annotations

import json
import re
from pathlib import Path

from . import data as datalib
from . import rustscan as rs
from .model import Element, Evidence, Ref, Status, decide_status

# Namespaces whose behaviours the sl-proto template pipeline serializes generically for every
# spawned object (initial state). This is codec evidence, not game logic.
GENERIC_SERIALIZER_NOTE = "initial state via sl-proto templates (schema-driven writer)"


def _subsystem(name: str) -> str:
    short = name.split("::")[0]
    head = short.split(".")[0].split("+")[0]
    return head or "(global)"


def _ref(file: str, line: int, symbol: str = "") -> Ref:
    return Ref(file=file, line=line, symbol=symbol)


def _dedup_tests(names: list[str]) -> list[str]:
    return sorted(set(names))


class Builder:
    def __init__(self, data: datalib.Data, idx: rs.RustIndex, verified: dict):
        self.data = data
        self.idx = idx
        self.verified = verified  # key -> {note, date}
        self.elements: list[Element] = []
        self.notes: list[str] = []
        # behaviours instantiated anywhere in identities.json (script -> count)
        self.used_behaviours: dict[str, int] = {}
        for section in ("scene", "prefabs", "nested"):
            for obj in (data.identities or {}).get(section, []) or []:
                for b in obj.get("behaviours", []) or []:
                    s = b.get("script")
                    if s:
                        self.used_behaviours[s] = self.used_behaviours.get(s, 0) + 1
        # prefab asset ids known to the world data
        self.prefab_ids: set[int] = set()
        for section in ("scene", "prefabs", "nested"):
            for obj in (data.identities or {}).get(section, []) or []:
                if isinstance(obj.get("asset_id"), int):
                    self.prefab_ids.add(obj["asset_id"])
        # room prefab names from mapgen
        self.room_prefabs: set[str] = set()
        for room in (data.mapgen or {}).get("rooms", {}).values():
            if isinstance(room, dict) and room.get("prefab"):
                self.room_prefabs.add(room["prefab"])
        conns = (data.mapgen or {}).get("connectors", {})
        conn_list = conns.values() if isinstance(conns, dict) else conns
        for conn in conn_list:
            if isinstance(conn, dict) and conn.get("prefab"):
                self.room_prefabs.add(conn["prefab"])

    # -- helpers --------------------------------------------------------------------------------

    def _finalize(self, e: Element, mapped: bool) -> Element:
        rec = self.verified.get(e.key)
        if rec:
            e.evidence.verified = True
            e.notes.append(f"client verified: {rec.get('note', '')} ({rec.get('date', '?')})")
        e.status, extra = decide_status(e.evidence, mapped, e.category)
        e.limitations.extend(extra)
        e.tests = _dedup_tests(e.tests)
        self.elements.append(e)
        return e

    def _message_evidence(self, name: str) -> tuple[Evidence, list[Ref], list[str], bool]:
        """Codec/dispatch/logic evidence for a NetworkMessage by exact original name."""
        ev = Evidence()
        refs: list[Ref] = []
        tests: list[str] = []
        idx = self.idx
        id_sites = rs.sites_for_string(idx, name, "message")
        field_sites = rs.field_sites_for_string(idx, name)
        const_refs = rs.const_refs(idx, name)
        for s in id_sites + field_sites:
            refs.append(_ref(s.file, s.line, s.fn))
        for file, line, cname in const_refs[:4]:
            refs.append(_ref(file, line, cname))
        mapped = bool(id_sites or field_sites or const_refs)
        if not mapped:
            return ev, refs, tests, False

        # Codec: the name is used to compute a message id somewhere in src (pack/send or read).
        src_id = [s for s in id_sites + field_sites if "/tests/" not in s.file]
        ev.serializer = bool(src_id)

        # Handler: a dispatch guard in the server binary compares against this id, or a session
        # field id accessor is compared in a guard.
        main = "crates/slrusted/src/main.rs"
        if not any(f.path == main for f in idx.files):
            mains = [f.path for f in idx.files if f.path.endswith("/src/main.rs")]
            main = mains[0] if mains else main
        guards = idx.guards.get(main, [])
        const_names = {c for _, _, c in const_refs}
        field_names = {s.fn for s in field_sites}  # e.g. preferences_id
        # variables bound to this message id somewhere (let hitmarker = message_id(HITMARKER))
        bound_vars = {v for v, names in idx.id_bindings.items() if name in names}
        for g in guards:
            cond = " ".join(g.arg.split())  # normalize multiline guards
            # strip trailing commas inside call parens: message_id(X,) -> message_id(X)
            cond = re.sub(r",\s*\)", ")", cond)
            hit = name in cond
            hit |= any(f"message_id({c})" in cond or f"::{c})" in cond or f"({c})" in cond for c in const_names)
            hit |= any(f"{f}()" in cond for f in field_names)
            hit |= any(re.search(rf"\b{re.escape(v)}\b", cond) for v in bound_vars)
            if hit:
                ev.handler = True
                refs.append(_ref(g.file, g.line, "dispatch"))
                break
        if not ev.handler and any(
            s.file.endswith("sl-game/src/auth.rs") for s in src_id
        ) and name in ("CentralAuth.AuthenticationResponse", "EncryptedChannelManager+EncryptedMessageOutside"):
            ev.handler = True
            ev.logic = True  # AuthState::on_message runs the authentication/encryption flow
            refs.append(_ref("crates/sl-game/src/auth.rs", 278, "AuthState::on_message"))

        # Logic: a handler function exists on the session/game side for this message. Heuristic:
        # a guard dispatch calls session.on_* / a named handler, or a src file with the constant
        # also contains state-changing code paths. We only claim logic when a handler was found
        # AND the dispatch body calls into sl-game (session./doors./admin::...) - checked by
        # scanning the guard's following 40 lines.
        if ev.handler:
            main_file = next((f for f in idx.files if f.path == main), None)
            if main_file:
                for g in guards:
                    if any(r.line == g.line and r.symbol == "dispatch" for r in refs):
                        lines = main_file.text.splitlines()[g.line - 1 : g.line + 60]
                        body = "\n".join(lines)
                        # skip the guard condition itself: logic is what the arm calls
                        brace = body.find("=>")
                        if brace >= 0:
                            body = body[brace:]
                        if any(k in body for k in ("session.", "doors.", "admin::", "auth.", "inventories", "players.")):
                            ev.logic = True
                        break
        # Sending-only messages (server -> client): logic is the code building the payload.
        if not ev.handler and ev.serializer:
            send_vars = {s.fn for s in field_sites} | {
                v for v, names in idx.id_bindings.items() if name in names
            }
            for s in src_id:
                f = next((f for f in idx.files if f.path == s.file), None)
                if f is None:
                    continue
                lines = f.text.splitlines()
                window = "\n".join(lines[max(0, s.line - 25) : s.line + 5])
                if "pack(" in window or "send" in window.lower():
                    ev.logic = True
                    break
            if not ev.logic and send_vars:
                # payload packed elsewhere via a stored id: pack(self.hitmarker_id, ...)
                for f in idx.src_files():
                    if any(re.search(rf"pack\(\s*(?:self\.)?{re.escape(v)}\b", f.text) for v in send_vars):
                        ev.logic = True
                        break

        needles = [name] + [c for _, _, c in const_refs]
        # handler function names called from the matched dispatch arm
        handler_fns: list[str] = []
        main_file = next((f for f in idx.files if f.path == main), None)
        if ev.handler and main_file:
            for r in refs:
                if r.symbol == "dispatch":
                    body = "\n".join(main_file.text.splitlines()[r.line - 1 : r.line + 30])
                    handler_fns.extend(re.findall(r"\.((?:on|sss_on)_[a-z_0-9]+)\(", body))
        tests.extend(rs.wire_test_hits(idx, [name] + handler_fns))
        # test files computing this message id through a constant also count
        test_id_files = {
            s.file for s in id_sites + field_sites if "/tests/" in s.file
        }
        for tf in test_id_files:
            fobj = next((f for f in idx.files if f.path == tf), None)
            if fobj:
                tests.extend(f"{tf}::{n}" for _, n in fobj.test_fns)
        ev.wire_test = bool(tests)
        unit = rs.unit_test_hits(idx, name)
        ev.unit_test = bool(unit)
        tests.extend(unit)
        return ev, refs, tests, mapped

    # -- categories -----------------------------------------------------------------------------

    def messages(self) -> None:
        schema = self.data.schema
        if not schema:
            return
        for m in schema.get("messages", []):
            name = m.get("name", "?")
            e = Element(
                key=f"message:{name}",
                name=name,
                category="message",
                subsystem=_subsystem(name),
                source="schema.json messages (tools/schema-extract, Mono.Cecil)",
                id=m.get("id"),
                fmt={
                    "fields": m.get("fields", []),
                    "write_steps": m.get("write_steps"),
                    "writer": m.get("writer"),
                },
            )
            ev, refs, tests, mapped = self._message_evidence(name)
            e.evidence, e.rust_refs, e.tests = ev, refs, tests
            if name.startswith("Mirror."):
                # mirror-proto implements Mirror's own messages natively (messages.rs names).
                if rs.literal_occurrences(self.idx, f'"{name}"', tests=False):
                    e.evidence.serializer = True
                    e.evidence.handler = True
                    e.evidence.logic = True
                    e.rust_refs.append(_ref("crates/mirror-proto/src/messages.rs", 100, "Message::encode/decode"))
                    e.tests.extend(rs.wire_test_hits(self.idx, ["mirror_vectors"]))
                    e.evidence.wire_test = True
                    mapped = True
            if not mapped:
                e.notes.append("registered to keep clients connected; payload not processed")
            self._finalize(e, mapped)

    def remote_calls(self) -> None:
        schema = self.data.schema
        if not schema:
            return
        idx = self.idx
        main = "crates/slrusted/src/main.rs"
        if not any(f.path == main for f in idx.files):
            mains = [f.path for f in idx.files if f.path.endswith("/src/main.rs")]
            main = mains[0] if mains else main
        guards = idx.guards.get(main, [])
        main_file = next((f for f in idx.files if f.path == main), None)
        # local `let xxx_hash = function_hash(...)` bindings in main.rs
        import re

        local_hash_bindings: dict[str, str] = {}
        if main_file:
            consts = {n: v for (fp, n), v in idx.consts_by_name.items() if fp == main}
            for m in re.finditer(rf"let\s+(\w+_hash)\s*=\s*function_hash\(\s*({rs.ARG})\s*,?\s*\)", main_file.text):
                value = rs._resolve(m.group(2), consts, idx.const_values)
                if value is not None:
                    local_hash_bindings[m.group(1)] = value
        for b in schema.get("behaviours", []):
            for rc in b.get("remote_calls", []):
                sig = rc.get("signature", "?")
                kind = rc.get("kind", "?")
                category = {"Command": "command", "ClientRpc": "client_rpc", "TargetRpc": "target_rpc"}.get(kind, "command")
                method = sig.split("::")[-1].split("(")[0]
                e = Element(
                    key=f"{category}:{sig}",
                    name=sig,
                    category=category,
                    subsystem=_subsystem(b.get("name", sig)),
                    source=f"schema.json behaviours[{b.get('name')}] (Weaver cctor registration)",
                    id=rc.get("hash"),
                    fmt={"behaviour": b.get("name"), "kind": kind, "requires_authority": rc.get("requires_authority")},
                )
                ev = Evidence()
                refs: list[Ref] = []
                tests: list[str] = []
                hash_sites = rs.sites_for_string(idx, sig, "hash")
                const_refs = rs.const_refs(idx, sig)
                for s in hash_sites:
                    refs.append(_ref(s.file, s.line, s.fn))
                for file, line, cname in const_refs[:4]:
                    refs.append(_ref(file, line, cname))
                mapped = bool(hash_sites or const_refs)
                if mapped:
                    ev.serializer = any("/tests/" not in s.file for s in hash_sites) or bool(const_refs)
                    const_names = {c for _, _, c in const_refs}
                    if kind == "Command":
                        # dispatch guard in main.rs on function_hash / *_hash / command_hash()
                        for g in guards:
                            cond = " ".join(g.arg.split())
                            cond = re.sub(r",\s*\)", ")", cond)
                            hit = sig in cond
                            hit |= any(c in cond for c in const_names)
                            hit |= any(b in cond for b, v in local_hash_bindings.items() if v == sig)
                            hit |= "command_hash()" in cond and any(
                                s.file.endswith(("doors.rs", "inventory.rs")) for s in hash_sites
                            )
                            if hit:
                                ev.handler = True
                                refs.append(_ref(g.file, g.line, "dispatch"))
                                if main_file:
                                    body = "\n".join(main_file.text.splitlines()[g.line - 1 : g.line + 80])
                                    brace = body.find("=>")
                                    if brace >= 0:
                                        body = body[brace:]
                                    if any(k in body for k in ("session.", "doors.", "admin::", "inventories", "players.")):
                                        ev.logic = True
                                break
                    else:
                        # Server-sent RPC: logic is the code that builds and sends the call.
                        for s in hash_sites:
                            if "/tests/" in s.file:
                                continue
                            f = next((f for f in idx.files if f.path == s.file), None)
                            if f is None:
                                continue
                            window = "\n".join(f.text.splitlines()[max(0, s.line - 30) : s.line + 10])
                            if "RemoteCall" in window or "rpc" in window.lower() or "send" in window.lower():
                                ev.logic = True
                                break
                        if not ev.logic and const_refs:
                            # constant defined but maybe used via a helper that takes &str
                            for file, line, cname in const_refs:
                                f = next((f for f in idx.files if f.path == file), None)
                                if f and f.text.count(cname) > 1:
                                    ev.logic = True
                                    break
                    tests.extend(rs.wire_test_hits(idx, [sig, method]))
                    ev.wire_test = bool(tests)
                    unit = rs.unit_test_hits(idx, sig) or rs.unit_test_hits(idx, method)
                    ev.unit_test = bool(unit)
                    tests.extend(unit)
                e.evidence, e.rust_refs, e.tests = ev, refs, tests
                self._finalize(e, mapped)

    def behaviours(self) -> None:
        schema = self.data.schema
        if not schema:
            return
        idx = self.idx
        for b in schema.get("behaviours", []):
            name = b.get("name", "?")
            short = name.rsplit(".", 1)[-1]
            used = self.used_behaviours.get(name, 0) or self.used_behaviours.get(short, 0)
            e = Element(
                key=f"behaviour:{name}",
                name=name,
                category="behaviour",
                subsystem=_subsystem(name),
                source="schema.json behaviours (tools/schema-extract)",
                fmt={
                    "base": b.get("base"),
                    "abstract": b.get("is_abstract"),
                    "overrides_on_serialize": b.get("overrides_on_serialize"),
                    "sync_vars": len(b.get("sync_vars", [])),
                    "sync_objects": len(b.get("sync_objects", [])),
                    "remote_calls": len(b.get("remote_calls", [])),
                    "instances_in_world_data": used,
                },
            )
            ev = Evidence()
            refs: list[Ref] = []
            tests: list[str] = []
            occ = rs.literal_occurrences(idx, f'"{name}"', tests=False) + rs.literal_occurrences(idx, f'"{short}"', tests=False)
            mapped = bool(occ) or used > 0
            if used > 0:
                ev.serializer = True
                e.notes.append(GENERIC_SERIALIZER_NOTE)
                refs.append(_ref("crates/sl-proto/src/templates.rs", 372, "behaviour()"))
            for file, line in occ[:6]:
                refs.append(_ref(file, line))
            if occ:
                ev.serializer = True
                # explicit game logic: behaviour_index("<name>") outside sl-proto
                explicit = [
                    (f, l) for f, l in idx.behaviour_refs.get(short, []) + idx.behaviour_refs.get(name, [])
                    if "/tests/" not in f
                ]
                if explicit:
                    ev.logic = True
                    for f, l in explicit[:4]:
                        refs.append(_ref(f, l, "behaviour_index"))
                # sync var writes through set_sync_var(..., "<name>", ...)
                for f in idx.src_files():
                    if f'"{short}"' in f.text and "set_sync_var" in f.text:
                        ev.logic = True
                        break
            if b.get("overrides_on_serialize"):
                e.limitations.append("custom OnSerialize: initial tail must be hand-written per class")
            tests.extend(rs.wire_test_hits(idx, [name, short]))
            ev.wire_test = bool(tests)
            unit = rs.unit_test_hits(idx, short)
            ev.unit_test = bool(unit)
            tests.extend(unit)
            e.evidence, e.rust_refs, e.tests = ev, refs, tests
            if not mapped:
                e.notes.append("no prefab/scene instance in extracted world data and no Rust reference")
            self._finalize(e, mapped)

    def syncvars(self) -> None:
        schema = self.data.schema
        if not schema:
            return
        idx = self.idx
        # sync vars written by name via set_sync_var
        written: set[str] = set()
        import re

        for f in idx.src_files():
            for m in re.finditer(r'set_sync_var\([^;]*?"([A-Za-z_][A-Za-z0-9_]*)"\s*,\s*(?:json!|&|Some)', f.text, re.S):
                written.add(m.group(1))
        for b in schema.get("behaviours", []):
            bname = b.get("name", "?")
            short_b = bname.rsplit(".", 1)[-1]
            for sv in b.get("sync_vars", []):
                vname = sv.get("name", "?")
                e = Element(
                    key=f"syncvar:{bname}.{vname}",
                    name=f"{bname}.{vname}",
                    category="syncvar",
                    subsystem=_subsystem(bname),
                    source=f"schema.json behaviours[{bname}].sync_vars",
                    id=sv.get("dirty_bit"),
                    fmt={"type": sv.get("type"), "hook": sv.get("hook"), "initializer": sv.get("initializer")},
                )
                ev = Evidence()
                refs: list[Ref] = []
                tests: list[str] = []
                name_refs = idx.syncvar_refs.get(vname, [])
                src_refs = [(f, l) for f, l in name_refs if "/tests/" not in f]
                mapped = bool(name_refs) or vname in written or self.used_behaviours.get(bname, 0) > 0
                if self.used_behaviours.get(bname, 0) > 0:
                    ev.serializer = True
                    e.notes.append(GENERIC_SERIALIZER_NOTE)
                for f, l in src_refs[:4]:
                    refs.append(_ref(f, l, "sync_var_index"))
                if src_refs or vname in written:
                    ev.logic = True
                    ev.serializer = True
                tests.extend(rs.wire_test_hits(idx, [f"{short_b}.{vname}", vname]) if vname not in ("Info",) else [])
                ev.wire_test = bool(tests)
                unit = rs.unit_test_hits(idx, vname)
                ev.unit_test = bool(unit)
                tests.extend(unit)
                e.evidence, e.rust_refs, e.tests = ev, refs, tests
                self._finalize(e, mapped)

    def syncobjects(self) -> None:
        schema = self.data.schema
        if not schema:
            return
        idx = self.idx
        for b in schema.get("behaviours", []):
            bname = b.get("name", "?")
            for so in b.get("sync_objects", []):
                sname = so.get("name", "?")
                e = Element(
                    key=f"syncobject:{bname}.{sname}",
                    name=f"{bname}.{sname}",
                    category="syncobject",
                    subsystem=_subsystem(bname),
                    source=f"schema.json behaviours[{bname}].sync_objects",
                    fmt={"type": so.get("type")},
                )
                ev = Evidence()
                refs: list[Ref] = []
                tests: list[str] = []
                mapped = self.used_behaviours.get(bname, 0) > 0
                if mapped:
                    ev.serializer = True  # generic SyncList in mirror-proto ComponentState
                    refs.append(_ref("crates/mirror-proto/src/component.rs", 119, "SyncList"))
                    e.notes.append(GENERIC_SERIALIZER_NOTE)
                occ = rs.literal_occurrences(idx, sname, tests=False)
                # explicit per-list logic (physics module, effects, ...)
                for f, l in occ[:6]:
                    if "/tests/" not in f:
                        refs.append(_ref(f, l))
                logic_hints = {
                    "PhysicsModuleSyncData": "pickups",
                    "SleepingModuleSyncData": "pickups",
                    "<EffectIntensities>k__BackingField": "effects",
                }
                hint = logic_hints.get(sname)
                if hint:
                    hits = rs.literal_occurrences(idx, sname, tests=False)
                    if hits:
                        ev.logic = True
                tests.extend(rs.wire_test_hits(idx, [sname]))
                ev.wire_test = bool(tests)
                ev.unit_test = bool(rs.unit_test_hits(idx, sname))
                e.evidence, e.rust_refs, e.tests = ev, refs, tests
                self._finalize(e, mapped)

    def serializers(self) -> None:
        schema = self.data.schema
        if not schema:
            return
        idx = self.idx
        values_text = ""
        for f in idx.files:
            if f.path == "crates/sl-proto/src/values.rs":
                values_text = f.text
        builtin_methods = set()
        import re

        for m in re.finditer(r'"(Write[A-Za-z0-9]+)"', values_text):
            builtin_methods.add(m.group(1))
        custom_methods = set(re.findall(r'"([A-Za-z0-9_.]+::Write[A-Za-z0-9]+)"', values_text))
        unsupported = set(re.findall(r'UnsupportedWriter\(method', values_text))
        for ty, writer in sorted(schema.get("writers", {}).items()):
            e = Element(
                key=f"serializer:{ty}",
                name=ty,
                category="serializer",
                subsystem=_subsystem(ty),
                source="schema.json writers (Weaver InitReadWriters)",
                fmt={"writer": writer, "generated_steps": len(schema.get("generated_writers", {}).get(ty, []) or [])},
            )
            ev = Evidence()
            refs: list[Ref] = []
            mapped = False
            method = writer.split("::")[-1]
            cls = writer.rsplit("::", 1)[0]
            if writer.startswith("Mirror.NetworkWriterExtensions::") and method in builtin_methods:
                ev.serializer = True
                mapped = True
                refs.append(_ref("crates/sl-proto/src/values.rs", 49, "builtin()"))
            elif writer.startswith("Mirror.GeneratedNetworkCode::"):
                steps = schema.get("generated_writers", {}).get(ty)
                if steps is not None:
                    # every step must resolve to a builtin or a ported custom writer
                    ok = True
                    for st in steps:
                        call = st.get("call", "")
                        if call.startswith("Mirror.NetworkWriterExtensions::"):
                            if call.split("::")[-1] not in builtin_methods:
                                ok = False
                        elif call in custom_methods:
                            pass
                        elif call.startswith("Mirror.GeneratedNetworkCode::"):
                            pass  # nested generated writer; assumed covered recursively
                        else:
                            ok = False
                    ev.serializer = ok
                    mapped = True
                    refs.append(_ref("crates/sl-proto/src/values.rs", 148, "encode()"))
                    if not ok:
                        e.limitations.append("a generated write step calls an unported writer")
                else:
                    mapped = True
                    e.limitations.append("generated writer steps missing from schema")
            elif writer in custom_methods:
                ev.serializer = True
                mapped = True
                refs.append(_ref("crates/sl-proto/src/values.rs", 87, "custom()"))
            else:
                # Hand-written game writer: ported natively somewhere? Look for the class or
                # the message/type name in mirror-proto / sl-game codecs.
                occ = rs.literal_occurrences(idx, ty, tests=False)
                if occ:
                    mapped = True
                    for f, l in occ[:4]:
                        refs.append(_ref(f, l))
                    e.limitations.append("hand-written game writer; native port not proven by the scanner")
                else:
                    mapped = False
            # dedicated byte-for-byte tests
            tests = rs.wire_test_hits(idx, [ty])
            ev.wire_test = bool(tests)
            ev.unit_test = bool(rs.unit_test_hits(idx, ty))
            e.tests = tests
            e.evidence, e.rust_refs = ev, refs
            if ty == "PlayerRoles.Ragdolls.RagdollData":
                e.limitations.append("explicitly UnsupportedWriter in sl-proto; set by game code before spawn")
            self._finalize(e, mapped)

    def enums(self) -> None:
        schema = self.data.schema
        if not schema:
            return
        idx = self.idx
        for en in schema.get("enums", []):
            name = en.get("name", "?")
            short = name.rsplit(".", 1)[-1]
            e = Element(
                key=f"enum:{name}",
                name=name,
                category="enum",
                subsystem=_subsystem(name),
                source="schema.json enums",
                fmt={"underlying": en.get("underlying"), "flags": en.get("is_flags"), "values": len(en.get("values", []))},
            )
            ev = Evidence()
            refs: list[Ref] = []
            # runtime lookup through the schema counts as a codec
            occ = rs.literal_occurrences(idx, f'"{short}"', tests=False) + rs.literal_occurrences(idx, f'"{name}"', tests=False)
            mapped = bool(occ)
            if occ:
                ev.serializer = True
                for f, l in occ[:4]:
                    refs.append(_ref(f, l))
            tests = rs.wire_test_hits(idx, [name])
            ev.wire_test = bool(tests)
            ev.unit_test = bool(rs.unit_test_hits(idx, short))
            e.tests = tests
            e.evidence, e.rust_refs = ev, refs
            self._finalize(e, mapped)

    def _named_values(self, enum_name: str, category: str, const_modules: list[tuple[str, str]]) -> None:
        """Per-value rows for ItemType / RoleTypeId with the Rust named constants."""
        schema = self.data.schema
        if not schema:
            return
        idx = self.idx
        enums = datalib.enums_by_name(schema)
        en = enums.get(enum_name)
        if not en:
            self.notes.append(f"enum {enum_name} missing from schema; {category} rows skipped")
            return
        # gather Rust constants from the given (file suffix, module) pairs
        rust_values: dict[int, list[tuple[str, int, str]]] = {}
        for f in idx.src_files():
            for key, entries in idx.enum_consts.items():
                if not key.startswith(f.path + "::"):
                    continue
                mod = key.split("::")[-1]
                if not any(f.path.endswith(fs) and mod == cm for fs, cm in const_modules):
                    continue
                for cname, line, ty, value in entries:
                    rust_values.setdefault(value, []).append((f.path, line, cname))
        item_scripts = {}
        for it in (self.data.items or {}).get("items", []):
            item_scripts[it.get("item_type")] = it
        role_scripts = {}
        for r in self.data.roles or []:
            role_scripts.setdefault(r.get("role"), r)
        for v in en.get("values", []):
            vname, value = v.get("name"), v.get("value")
            e = Element(
                key=f"{category}:{vname}",
                name=f"{enum_name}.{vname}",
                category=category,
                subsystem=enum_name,
                source=f"schema.json enums[{enum_name}]",
                id=value,
                fmt={},
            )
            ev = Evidence()
            refs: list[Ref] = []
            tests: list[str] = []
            consts = rust_values.get(value, [])
            mapped = bool(consts)
            if consts:
                ev.serializer = True
                for f, l, c in consts[:3]:
                    refs.append(_ref(f, l, c))
            if category == "item_type":
                it = item_scripts.get(value)
                if it:
                    e.fmt["script"] = it.get("script")
                    e.fmt["category"] = it.get("category")
                    script = it.get("script", "")
                    short = script.rsplit(".", 1)[-1]
                    occ = rs.literal_occurrences(idx, script, tests=False)
                    if occ:
                        ev.logic = True
                        mapped = True
                        for f, l in occ[:3]:
                            refs.append(_ref(f, l))
                    elif consts:
                        # constant exists; look for its uses in game logic
                        for f, l, c in consts:
                            fobj = next((x for x in idx.files if x.path == f), None)
                            if fobj and fobj.text.count(c) > 1:
                                ev.logic = True
                                break
                    tests.extend(rs.wire_test_hits(idx, [script, short]))
            elif category == "role_type":
                r = role_scripts.get(value)
                if r:
                    e.fmt["script"] = r.get("script")
                if consts:
                    for f, l, c in consts:
                        fobj = next((x for x in idx.files if x.path == f), None)
                        if fobj and fobj.text.count(c) > 1:
                            ev.logic = True
                            break
                script = (r or {}).get("script", "")
                if script:
                    tests.extend(rs.wire_test_hits(idx, [script, script.rsplit(".", 1)[-1]]))
            ev.wire_test = bool(tests)
            ev.unit_test = bool(rs.unit_test_hits(idx, vname))
            e.tests = tests
            e.evidence, e.rust_refs = ev, refs
            self._finalize(e, mapped)

    def item_types(self) -> None:
        self._named_values("ItemType", "item_type", [("inventory.rs", "item"), ("inventory.rs", "category")])

    def role_types(self) -> None:
        self._named_values("RoleTypeId", "role_type", [("roles.rs", "role"), ("roles.rs", "team")])

    def status_effects(self) -> None:
        schema = self.data.schema
        if not schema:
            return
        idx = self.idx
        # Effect enum name -> full class mapping in effects.rs
        mapping: dict[str, str] = {}
        import re

        for f in idx.src_files():
            if not f.path.endswith("effects.rs"):
                continue
            for m in re.finditer(r'Self::([A-Za-z0-9_]+) => "(CustomPlayerEffects\.[A-Za-z0-9_]+)"', f.text):
                mapping[m.group(2)] = m.group(1)
            # variants whose class path is a constant elsewhere (Scp244's Hypothermia)
            for m in re.finditer(r'Self::([A-Za-z0-9_]+) => "([A-Za-z0-9_]+)"', f.text):
                mapping.setdefault("short:" + m.group(2), m.group(1))
        for name in sorted(schema.get("status_effects", {})):
            short = name.rsplit(".", 1)[-1]
            e = Element(
                key=f"status_effect:{name}",
                name=name,
                category="status_effect",
                subsystem="CustomPlayerEffects",
                source="schema.json status_effects (StatusEffectBase subclasses)",
                fmt={},
            )
            ev = Evidence()
            refs: list[Ref] = []
            tests: list[str] = []
            variant = mapping.get(name)
            if variant is None:
                # some effects live outside CustomPlayerEffects (Scp244's Hypothermia)
                variant = mapping.get("short:" + short)
            mapped = variant is not None
            if variant:
                ev.serializer = True  # intensity SyncList entry via the effects module
                ev.logic = True
                refs.append(_ref("crates/sl-game/src/effects.rs", 20, f"Effect::{variant}"))
                tests.extend(rs.wire_test_hits(idx, [name, short]))
                ev.unit_test = bool(rs.unit_test_hits(idx, variant))
            else:
                occ = rs.literal_occurrences(idx, f'"{name}"', tests=False)
                if occ:
                    mapped = True
                    for f, l in occ[:3]:
                        refs.append(_ref(f, l))
                    e.limitations.append("class referenced but not in the Effect enum")
            ev.wire_test = bool(tests)
            e.tests = tests
            e.evidence, e.rust_refs = ev, refs
            self._finalize(e, mapped)

    def damage_handlers(self) -> None:
        schema = self.data.schema
        if not schema:
            return
        idx = self.idx
        # DamageHandlerBase subclasses live in the behaviours list? No: they are plain classes.
        # The schema does not enumerate them; use the known ports plus the writers table and
        # the classes named in damage.rs doc comments.
        import re

        names: set[str] = set()
        for f in idx.files:
            if f.path.endswith("damage.rs"):
                for m in re.finditer(r"`([A-Za-z0-9_]*DamageHandler)`", f.text):
                    names.add(m.group(1))
        # also every *DamageHandler type appearing in RPC signatures (custom serialization)
        for b in schema.get("behaviours", []):
            for rc in b.get("remote_calls", []):
                for m in re.finditer(r"([A-Za-z0-9_.]*DamageHandler)", rc.get("signature", "")):
                    names.add(m.group(1).rsplit(".", 1)[-1])
        for k in schema.get("writers", {}):
            if k.endswith("DamageHandler") or k.endswith("DamageHandlerBase"):
                names.add(k.rsplit(".", 1)[-1])
        for name in sorted(names):
            e = Element(
                key=f"damage_handler:{name}",
                name=name,
                category="damage_handler",
                subsystem="PlayerStatsSystem",
                source="damage.rs doc references + schema RPC signatures (not a full schema enumeration)",
                fmt={},
            )
            e.limitations.append("schema-extract does not enumerate DamageHandlerBase subclasses; list may be incomplete")
            ev = Evidence()
            refs: list[Ref] = []
            occ = rs.literal_occurrences(idx, name, tests=False)
            mapped = bool(occ)
            if occ:
                ev.serializer = any("damage.rs" in f for f, _ in occ)
                ev.logic = ev.serializer
                for f, l in occ[:4]:
                    refs.append(_ref(f, l))
            tests = rs.wire_test_hits(idx, [name])
            ev.wire_test = bool(tests)
            ev.unit_test = bool(rs.unit_test_hits(idx, name))
            e.tests = tests
            e.evidence, e.rust_refs = ev, refs
            self._finalize(e, mapped)

    def subroutines(self) -> None:
        roles = self.data.roles
        if not roles:
            return
        idx = self.idx
        seen: set[tuple[int, str]] = set()
        for r in roles:
            role = r.get("role")
            for i, s in enumerate(r.get("subroutines", []) or []):
                script = s.get("script", "?")
                if (role, script) in seen:
                    continue
                seen.add((role, script))
                short = script.rsplit(".", 1)[-1]
                e = Element(
                    key=f"subroutine:{role}:{script}",
                    name=script,
                    category="subroutine",
                    subsystem=_subsystem(script),
                    source="roles.json subroutines (SubroutineManagerModule.AllSubroutines order)",
                    id=i + 1,  # SyncIndex
                    fmt={"role": role, "sync_index": i + 1},
                )
                ev = Evidence()
                refs: list[Ref] = []
                occ = rs.literal_occurrences(idx, short, tests=False)
                mapped = bool(occ)
                if occ:
                    for f, l in occ[:4]:
                        refs.append(_ref(f, l))
                    ev.serializer = True  # SubroutineMessage codec is generic
                    # Logic path 1: the params struct names the class only via
                    # index(".Class")/fields(".Class"); its fields (p.blink, params.snap...)
                    # are then used in command/update code. Map class -> field and look for uses.
                    field_map: dict[str, str] = {}
                    for path in {f for f, _ in occ if "/tests/" not in f}:
                        fobj = next((x for x in idx.files if x.path == path), None)
                        if fobj is None:
                            continue
                        for m in re.finditer(r"(\w+)\s*:\s*(?:index|fields)\(\s*\"([^\"]+)\"\s*\)", fobj.text):
                            if m.group(2).endswith(short) or m.group(2).endswith("." + short.rsplit(".", 1)[-1]):
                                field_map[path] = m.group(1)
                    for path, field in field_map.items():
                        fobj = next((x for x in idx.files if x.path == path), None)
                        if fobj is None:
                            continue
                        uses = [
                            line for line in fobj.text.splitlines()
                            if re.search(rf"\b(?:p|params|self)\.{re.escape(field)}\b", line.split("//")[0])
                            and not line.lstrip().startswith("//")
                        ]
                        # exclude the params construction itself (field: index(...))
                        uses = [u for u in uses if "index(" not in u and "fields(" not in u]
                        if uses:
                            ev.logic = True
                            break
                    # Logic path 2: the class leaf appears in real code of a handling module.
                    if not ev.logic:
                        leaf = short.rsplit(".", 1)[-1]
                        for path in {f for f, _ in occ if "/tests/" not in f}:
                            fobj = next((x for x in idx.files if x.path == path), None)
                            if fobj is None:
                                continue
                            handles = "on_command" in fobj.text or "fn update" in fobj.text
                            used = any(
                                leaf in line.split("//")[0] and not line.lstrip().startswith("//")
                                and "index(" not in line and "fields(" not in line
                                for line in fobj.text.splitlines()
                            )
                            if handles and used:
                                ev.logic = True
                                break
                    if not ev.logic:
                        e.limitations.append("subroutine named in role params but no command/update handling matched")
                tests = rs.wire_test_hits(idx, [short])
                ev.wire_test = bool(tests)
                ev.unit_test = bool(rs.unit_test_hits(idx, short))
                e.tests = tests
                e.evidence, e.rust_refs = ev, refs
                self._finalize(e, mapped)

    def prefabs(self) -> None:
        identities = self.data.identities
        if not identities:
            return
        idx = self.idx
        by_id: dict[int, dict] = {}
        for p in identities.get("prefabs", []):
            by_id[p.get("asset_id")] = p
        for asset_id, p in sorted(by_id.items()):
            pname = p.get("object", "?")
            e = Element(
                key=f"prefab:{asset_id}",
                name=pname,
                category="prefab",
                subsystem="world",
                source="identities.json prefabs (NetworkIdentity._assetId)",
                id=asset_id,
                fmt={"behaviours": [b.get("script") for b in p.get("behaviours", [])]},
            )
            ev = Evidence()
            refs: list[Ref] = []
            # every prefab in identities.json is spawnable through the template pipeline
            ev.serializer = True
            ev.logic = True  # spawn path instantiates every template generically
            refs.append(_ref("crates/sl-game/src/objects.rs", 22, "instantiate"))
            occ = rs.literal_occurrences(idx, f'"{pname}"', tests=False)
            for f, l in occ[:3]:
                refs.append(_ref(f, l))
            tests = rs.wire_test_hits(idx, [pname])
            ev.wire_test = bool(tests)
            ev.unit_test = bool(rs.unit_test_hits(idx, pname))
            e.tests = tests
            e.evidence, e.rust_refs = ev, refs
            e.notes.append("generic template spawn; per-prefab gameplay depends on its behaviours")
            self._finalize(e, True)

    def scene_objects(self) -> None:
        identities = self.data.identities
        if not identities:
            return
        idx = self.idx
        for s in identities.get("scene", []):
            sid = s.get("scene_id", "?")
            name = s.get("object", "?")
            e = Element(
                key=f"scene_object:{sid}",
                name=name,
                category="scene_object",
                subsystem="facility",
                source="identities.json scene (NetworkIdentity.sceneId)",
                id=sid,
                fmt={"asset_id": s.get("asset_id"), "behaviours": [b.get("script") for b in s.get("behaviours", [])]},
            )
            ev = Evidence(serializer=True, logic=True)
            refs = [_ref("crates/sl-game/src/objects.rs", 81, "spawn_scene_objects")]
            tests = rs.wire_test_hits(idx, [name])
            ev.wire_test = bool(tests)
            ev.unit_test = bool(rs.unit_test_hits(idx, name))
            e.tests = tests
            e.evidence, e.rust_refs = ev, refs
            self._finalize(e, True)

    def rooms(self) -> None:
        mapgen = self.data.mapgen
        if not mapgen:
            return
        idx = self.idx
        colliders = (self.data.colliders or {}).get("prefabs", {})
        for key, room in sorted(mapgen.get("rooms", {}).items()):
            pname = room.get("prefab", key)
            e = Element(
                key=f"room:{pname}",
                name=pname,
                category="room",
                subsystem="mapgen",
                source=f"mapgen.json rooms[{key}] (path id key: extraction-run specific)",
                id=key,
                fmt={
                    "zone": room.get("zone"),
                    "shape": room.get("shape"),
                    "identities": len(room.get("identities", [])),
                    "colliders": len(colliders.get(f"room:{key}", [])),
                },
            )
            ev = Evidence(serializer=True, logic=True)
            refs = [_ref("crates/sl-mapgen/src", 1, "facility generation")]
            tests = rs.wire_test_hits(idx, [pname])
            ev.wire_test = bool(tests)
            ev.unit_test = bool(rs.unit_test_hits(idx, pname))
            e.tests = tests
            e.evidence, e.rust_refs = ev, refs
            e.notes.append("path-id room keys are not stable across extraction runs; compare by prefab name")
            self._finalize(e, True)

    def build_all(self) -> list[Element]:
        self.messages()
        self.remote_calls()
        self.behaviours()
        self.syncvars()
        self.syncobjects()
        self.serializers()
        self.enums()
        self.item_types()
        self.role_types()
        self.status_effects()
        self.damage_handlers()
        self.subroutines()
        self.prefabs()
        self.scene_objects()
        self.rooms()
        return self.elements


def load_verified(path: Path) -> dict:
    """Owner-maintained client verification records. Never generated by the tool."""
    if not path.is_file():
        return {}
    try:
        raw = json.loads(path.read_text(encoding="utf-8-sig"))
    except (json.JSONDecodeError, UnicodeDecodeError, OSError):
        return {}
    if not isinstance(raw, dict):
        return {}
    entries = raw.get("verified", raw)
    if not isinstance(entries, dict):
        return {}
    return {k: v for k, v in entries.items() if isinstance(v, dict)}