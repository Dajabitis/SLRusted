"""Emit x64 C ABI declarations and opt-in typed owner glue; no domain policy."""
import argparse
import json
import re
from pathlib import Path


SCALARS = {
    "u8": ("byte", 1), "i8": ("sbyte", 1), "u16": ("ushort", 2), "i16": ("short", 2),
    "u32": ("uint", 4), "i32": ("int", 4), "u64": ("ulong", 8), "i64": ("long", 8),
    "f32": ("float", 4), "f64": ("double", 8),
}

# These are the files the game code compiles. The lab has no separate maintained mirror.
CONSUMERS = {
    "command_wire.rs": Path("crates/slrusted/src/slforge/greenfield/command_wire.rs"),
    "Commands.g.cs": Path("slforge/greenfield/SLForge.Host.Game/Interop/Commands.g.cs"),
    "wire.rs": Path("crates/slrusted/src/slforge/greenfield/wire.rs"),
    "notification_routes.rs": Path("crates/slrusted/src/slforge/greenfield/notification_routes.rs"),
    "provider.rs": Path("crates/slrusted/src/slforge/greenfield/provider.rs"),
    "Wire.cs": Path("slforge/greenfield/SLForge.Host.Game/Interop/Wire.g.cs"),
    "EventProvider.cs": Path("slforge/greenfield/SLForge.Host.Game/Interop/EventProvider.g.cs"),
}

STAGED_DECISIONS = {"staged_decision", "staged_decision_utf8", "staged_decision_i32_utf8"}

RUST_RESERVED = set("""abstract as async await become box break const continue crate do dyn else enum
extern false final fn for gen if impl in let loop macro match mod move mut override priv pub ref
return self static struct super trait true try type typeof unsafe unsized use virtual where while
yield""".split())
TYPE_NAMES = {"Events", "Services", "ReadStatus", "NotificationStatus", "DecisionStatus", "Self", "Option", "LayoutKind", "InterestStatus", "EventSlot", "WireProof"}
MEMBER_NAMES = {"Bytes", "Major", "ContractMajor", "HasRequired", "Events", "Services", "GameIngress"}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def object_without_duplicates(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, f"duplicate JSON key {key}")
        result[key] = value
    return result


def read(path):
    return json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=object_without_duplicates)


def snake(name):
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


def pascal(name):
    return "".join(part.capitalize() for part in name.split("_"))


def service_rows(spec):
    if "services" in spec:
        return spec["services"]
    # Published V1 sources called this table reads, before it gained its first cold control.
    rows = spec["reads"]
    require(isinstance(rows, list) and all(isinstance(row, dict) and "shape" not in row for row in rows),
            "legacy reads must not declare a shape")
    return [dict(row, shape="read") for row in rows]


def validate(spec):
    common = {"major", "records", "notifications", "statuses"}
    require(set(spec) - {"managed_prefix", "owner_notification_groups", "event_offers", "commands"} in (common | {"reads"}, common | {"services"}), "contract keys")
    require(type(spec["major"]) is int and 0 < spec["major"] <= 0xffffffff, "major")
    statuses = spec["statuses"]
    required_families = {"NotificationStatus", "ReadStatus"}
    require(required_families <= set(statuses) <= required_families | {"InterestStatus", "DecisionStatus"}, "status families")
    for family, members in statuses.items():
        require(isinstance(members, dict) and members.get("Ok") == 0, f"{family}: missing Ok=0")
        require(all(re.fullmatch(r"[A-Z][A-Za-z0-9]*", name) and name not in {family, "Self"}
                    and type(code) is int and -(2**31) <= code < 2**31 for name, code in members.items())
                and len(set(members.values())) == len(members), f"{family}: invalid or duplicate status")
    records = spec["records"]
    require(isinstance(records, dict), "records")
    previous_records = set(SCALARS)
    for record, fields in records.items():
        require(re.fullmatch(r"[A-Z][A-Za-z0-9]*", record) and record not in TYPE_NAMES and fields, f"record {record}")
        used = set()
        for scalar, field in fields:
            require(scalar in previous_records and re.fullmatch(r"[a-z][a-z0-9]*(?:_[a-z][a-z0-9]*)*", field),
                    f"field {record}.{field}")
            require(field not in RUST_RESERVED and pascal(field) != record, f"reserved field {record}.{field}")
            require(pascal(field) not in used, f"repeated field {record}.{field}")
            used.add(pascal(field))
        previous_records.add(record)
    for group, slots in (("notifications", spec["notifications"]), ("services", service_rows(spec))):
        require(isinstance(slots, list), group)
        names = set(MEMBER_NAMES)
        if group == "notifications":
            names.add("EventSlot")
        proofs = set()
        for row in slots:
            if group == "notifications" and row.get("shape") == "owner_proof":
                parameters, keys = (), {"shape", "proof", "marker"}
                name, marker = row.get("proof"), row.get("marker")
                require(isinstance(name, str) and re.fullmatch(r"[A-Z][A-Za-z0-9]*", name)
                        and name not in proofs | {"WireProof", "Self"}, "owner proof name")
                require(isinstance(marker, str) and re.fullmatch(r"0x[0-7][0-9A-F]{7}", marker)
                        and int(marker, 16) > 65535, "owner proof marker must differ from ordinary statuses")
                require(row.get("required") is False, "owner proof must be optional")
                proofs.add(name)
            elif group == "notifications" and row.get("shape") == "owner_notification":
                parameters, keys = (), {"shape"}
                require(row.get("required") is False, "owner-only notification must be optional")
            elif group == "notifications" and row.get("shape") in STAGED_DECISIONS:
                parameters, keys = ("input", "proposal"), {"shape", "input", "proposal"}
                require("DecisionStatus" in statuses, "staged decision needs DecisionStatus")
                require(row.get("required") is False, "staged decision must be optional")
                require(row.get("input") != row.get("proposal"), "staged decision needs distinct input and proposal")
            elif group == "notifications" and row.get("shape") in {"borrowed_utf8", "borrowed_utf8_pair", "filtered_borrowed_utf8"}:
                parameters, keys = ("payload",), {"shape", "payload", "publishes_interest"}
                require(row.get("required") is False and row.get("publishes_interest") is False,
                        "borrowed notification must be optional and non-publishing")
            elif group == "notifications" and row.get("shape") == "filtered_borrowed_rows":
                parameters, keys = ("payload", "row_payload"), {"shape", "payload", "row_payload", "publishes_interest"}
                require(row.get("required") is False and row.get("publishes_interest") is False
                        and row.get("payload") != row.get("row_payload"),
                        "borrowed row notification needs distinct optional non-publishing records")
            elif group == "notifications" and row.get("shape") == "filtered_notification":
                parameters, keys = ("payload",), {"shape", "payload", "publishes_interest"}
                require(row.get("required") is False and row.get("publishes_interest") is False,
                        "filtered notification must be optional and non-publishing")
            elif group == "notifications":
                parameters, keys = ("payload",), {"payload"}
                if "publishes_interest" in row:
                    require(row["publishes_interest"] is False and row.get("required") is False,
                            "non-publishing notification must be optional")
                    keys.add("publishes_interest")
            elif row.get("shape") == "read":
                parameters, keys = ("handle", "result"), {"shape", "handle", "result"}
            elif row.get("shape") in {"list_read", "identity_read"}:
                parameters, keys = ("result",), {"shape", "result"}
                require(row.get("required") is False, "list read must be optional")
            else:
                require(row.get("shape") == "interest_word" and "InterestStatus" in statuses, "unknown service shape")
                parameters, keys = (), {"shape"}
            require(set(row) == {"name", "required", *keys}, f"shape of {group} row")
            name = row["name"]
            require(re.fullmatch(r"[A-Z][A-Za-z0-9]*", name) and name not in names and snake(name) not in RUST_RESERVED,
                    f"slot {name}")
            require(type(row["required"]) is bool and all(row[p] in records for p in parameters),
                    f"signature of {name}")
            names.add(name)
    owner_groups(spec)
    event_offers(spec)



def event_offers(spec):
    """Cold optional groups; derive the end of each all-or-none prefix from wire order."""
    offers = spec.get("event_offers", {})
    require(isinstance(offers, dict), "event offers")
    slots = {row["name"]: (i, row) for i, row in enumerate(spec["notifications"])}
    seen = set()
    groups = spec.get("owner_notification_groups", {})
    for name, members in offers.items():
        require(re.fullmatch(r"[A-Z][A-Za-z0-9]*", name), "event offer name")
        require(isinstance(members, list) and members, "event offer members")
        require(not groups or members in groups.values(), "event offer must match its complete owner route group")
        positions = []
        for slot in members:
            require(isinstance(slot, str) and slot in slots and slot not in seen,
                    "unknown or duplicate event offer member")
            index, row = slots[slot]
            require(index >= 6 and not row["required"] and (row.get("shape") == "owner_notification"
                    or ("payload" in row and row.get("publishes_interest") is False)),
                    "event offer must be an appended optional non-interest notification")
            seen.add(slot)
            positions.append(index)
        require(positions == list(range(positions[0], positions[0] + len(positions))),
                "event offer must keep contiguous wire order")
    return {name: (8 + 8 * (slots[members[-1]][0] + 1), members) for name, members in offers.items()}


def owner_groups(spec):
    """Cold code-generation metadata only; never part of managed or wire prefix projections."""
    if "owner_notification_groups" not in spec:
        return {}
    groups = spec["owner_notification_groups"]
    require(isinstance(groups, dict) and groups, "owner notification groups")
    slots = {row["name"]: (i, row) for i, row in enumerate(spec["notifications"])}
    seen = set()
    for name, members in groups.items():
        require(re.fullmatch(r"[a-z][a-z0-9]*(?:_[a-z][a-z0-9]*)*", name)
                and name not in RUST_RESERVED, "owner notification group name")
        require(isinstance(members, list) and members, "owner notification group members")
        positions = []
        for slot in members:
            require(isinstance(slot, str) and slot in slots and slot not in seen,
                    "unknown or duplicate owner notification")
            index, row = slots[slot]
            require(not row["required"] and (row.get("shape") == "owner_notification"
                    or (row.get("publishes_interest") is False and row.get("payload") in spec["records"])),
                    "owner glue needs optional non-interest typed notification")
            positions.append(index)
            seen.add(slot)
        require(positions == list(range(positions[0], positions[0] + len(positions))),
                "owner notification group must keep contiguous wire order")
    return groups


def render_owner_routes(groups, notifications):
    projections = {row["name"]: row["shape"] for row in notifications
                   if row.get("shape") in {"borrowed_utf8", "borrowed_utf8_pair", "filtered_borrowed_utf8",
                                          "filtered_borrowed_rows", "filtered_notification"}}
    owner_only = {row["name"] for row in notifications if row.get("shape") == "owner_notification"}
    lines = ["// Derived from wire.json; projection and admission remain hand-written."]
    for name, members in sorted(groups.items()):
        lines.append(f"owner_notification_group! {{ subscribe_{name};")
        for slot in members:
            rust = snake(slot)
            projector = "" if slot in owner_only else f", project_{rust}"
            if slot in projections:
                projector += f", {projections[slot]}"
            lines.append(f"    {slot}, {rust}, publish_{rust}{projector};")
        lines.extend(["}", ""])
    return "\n".join(lines).encode("utf-8")


def check_extension(old, new):
    """Same-major records and existing slots are immutable; only optional tail slots may be added."""
    validate(old)
    validate(new)
    require(old["major"] == new["major"], "different major needs distinct negotiation")
    for family, codes in old["statuses"].items():
        require(all(new["statuses"].get(family, {}).get(name) == code for name, code in codes.items()),
                f"changed published {family} status")
    for name, fields in old["records"].items():
        require(new["records"].get(name) == fields, f"changed published record {name}")
    pairs = (("notifications", old["notifications"], new["notifications"]),
             ("services", service_rows(old), service_rows(new)))
    for key, before, after in pairs:
        prefix = len(before)
        require(after[:prefix] == before, f"changed published {key} prefix")
        require(all(not slot["required"] for slot in after[prefix:]), f"new required {key} slot")


def layout(fields, records=None):
    offsets, cursor, alignment = [], 0, 1
    for scalar, _ in fields:
        if scalar in SCALARS:
            width = field_align = SCALARS[scalar][1]
        else:
            _, width, field_align = layout(records[scalar], records)
        cursor = (cursor + field_align - 1) // field_align * field_align
        offsets.append(cursor)
        cursor += width
        alignment = max(alignment, field_align)
    return offsets, (cursor + alignment - 1) // alignment * alignment, alignment


def managed_view(spec):
    """Select the immutable leading slots implemented by this managed host, not new routes."""
    if "managed_prefix" not in spec:
        return spec
    ends = spec["managed_prefix"]
    require(isinstance(ends, dict) and set(ends) == {"notifications", "services"}, "managed prefix keys")
    def through(rows, last):
        for index, row in enumerate(rows):
            if row["name"] == last:
                return rows[:index + 1]
        raise ValueError(f"unknown managed prefix endpoint: {last}")

    notifications = through(spec["notifications"], ends["notifications"])
    services = through(service_rows(spec), ends["services"])
    records = {row[key] for row in notifications for key in ("payload", "row_payload") if key in row}
    decisions = [row for row in notifications if row.get("shape") in STAGED_DECISIONS]
    for row in decisions:
        records.update((row["input"], row["proposal"]))
    for row in services:
        if row["shape"] == "read":
            records.update((row["handle"], row["result"]))
        elif row["shape"] in {"list_read", "identity_read"}:
            records.add(row["result"])
    for name in reversed(spec["records"]):
        if name in records:
            records.update(kind for kind, _ in spec["records"][name] if kind in spec["records"])
    statuses = dict(spec["statuses"])
    if not decisions:
        statuses.pop("DecisionStatus", None)
    if not any(row["shape"] == "interest_word" for row in services):
        statuses.pop("InterestStatus", None)
    if not any(row["shape"] == "list_read" for row in services):
        read_status = dict(statuses["ReadStatus"])
        read_status.pop("HostError", None)  # Introduced for list_read, not the old scalar read.
        statuses["ReadStatus"] = read_status
    view = {"major": spec["major"], "records": {k: v for k, v in spec["records"].items() if k in records},
            "statuses": statuses, "notifications": notifications, "services": services}
    check_extension(view, spec)
    if "event_offers" in spec:
        names = {row["name"] for row in notifications}
        view["event_offers"] = {name: members for name, members in spec["event_offers"].items()
                                if all(member in names for member in members)}
    return view


def command_outputs(spec):
    require(spec["major"] == 1 and set(spec["records"]) == {"CommandRequest", "CommandClaim"}, "invalid standalone command v1 contract")
    types = {"u32": ("u32","uint"), "i32": ("i32","int"), "u64": ("u64","ulong"),
             "bytes": ("*const u8","byte*")}
    rust = ["// Derived from wire.json; edit the contract, not this file."]
    cs = [rust[0], "using System.Runtime.InteropServices;", "namespace SLForge.Greenfield.Wire;"]
    for name, fields in spec["records"].items():
        rust += ["#[repr(C)]", f"pub(crate) struct {name} {{"] + [
            f"    pub(crate) {field}: {types[kind][0]}," for kind, field in fields] + ["}"]
        cs += ["[StructLayout(LayoutKind.Sequential)]", f"public unsafe struct {name}", "{"] + [
            f"    public {types[kind][1]} {pascal(field)};" for kind, field in fields] + ["}"]
    rust += ["#[repr(C)]", "#[derive(Default)]", "pub(crate) struct Commands {",
             "    pub(crate) bytes: u32,", "    pub(crate) major: u32,",
             '    pub(crate) query: Option<unsafe extern "C" fn(isize, *const CommandRequest, *mut CommandClaim, *mut u8, u32) -> i32>,',
             '    pub(crate) complete: Option<unsafe extern "C" fn(isize, u64, u32, *mut u8, u32, *mut u32) -> i32>,', "}"]
    cs += ["[StructLayout(LayoutKind.Sequential)]", "internal unsafe struct Commands", "{",
           "    internal uint Bytes, Major;",
           "    internal delegate* unmanaged[Cdecl]<nint, CommandRequest*, CommandClaim*, byte*, uint, int> Query;",
           "    internal delegate* unmanaged[Cdecl]<nint, ulong, uint, byte*, uint, uint*, int> Complete;", "}"]
    rust += ["#[repr(i32)]",
             '#[allow(dead_code, reason = "Shared managed/native ABI values; not all are constructed in Rust")]',
             "pub(crate) enum CommandStatus {"]
    cs += ["internal enum CommandStatus : int", "{"]
    for name, code in spec["statuses"].items():
        rust.append(f"    {name} = {code},")
        cs.append(f"    {name} = {code},")
    rust += ["}", "const _: () = {",
             "    assert!(core::mem::size_of::<Commands>() == 24);",
             "    assert!(core::mem::offset_of!(Commands, query) == 8);",
             "    assert!(core::mem::offset_of!(Commands, complete) == 16);",
             "    assert!(core::mem::size_of::<CommandRequest>() == 48);",
             "    assert!(core::mem::size_of::<CommandClaim>() == 16);"]
    for name, fields in spec["records"].items():
        for (kind, field), offset in zip(fields, spec["offsets"][name]):
            rust.append(f"    assert!(core::mem::offset_of!({name}, {field}) == {offset});")
    rust += ["};"]
    cs += ["}"]
    return {"command_wire.rs": ("\n".join(rust)+"\n").encode(),
            "Commands.g.cs": ("\n".join(cs)+"\n").encode()}

def outputs(spec):
    validate(spec)
    files = render_tables(spec)
    groups = owner_groups(spec)
    if groups:
        files["notification_routes.rs"] = render_owner_routes(groups, spec["notifications"])
    if "managed_prefix" in spec:
        managed = render_tables(managed_view(spec))
        for name in ("Wire.cs", "EventProvider.cs"):
            files[name] = managed[name]
    if "commands" in spec:
        files.update(command_outputs(spec["commands"]))
    return files


def render_tables(spec):
    notice = "// Derived from wire.json; edit the contract, not this file."
    rust = [notice, "use core::ffi::c_void;", "", f'pub(crate) const MAJOR: u32 = {spec["major"]};', ""]
    cs = [notice, "using System.Runtime.InteropServices;", "", "namespace SLForge.Greenfield.Wire;", ""]
    rp = [notice, "use super::wire::*;", ""]
    cp = [notice, "using SLForge.Greenfield.Wire;", "", "namespace SLForge.Greenfield.Game;",
          "", "internal static unsafe class EventProvider", "{"]
    proofs = [row for row in spec["notifications"] if row.get("shape") == "owner_proof"]
    if proofs:
        cs += ["internal static class WireProof", "{"]
        for row in proofs:
            rust.append(f'pub(crate) const {snake(row["proof"]).upper()}_PROOF: i32 = {row["marker"]};')
            cs.append(f'    internal const int {row["proof"]} = {row["marker"]};')
        rust.append("")
        cs += ["}", ""]
    for family, statuses in sorted(spec["statuses"].items()):
        rust.append("#[repr(i32)]")
        if family in {"DecisionStatus", "NotificationStatus", "ReadStatus"}:
            rust.append('#[allow(dead_code, reason = "Shared managed/native ABI values; not all are constructed in Rust")]')
        rust.append(f"pub(crate) enum {family} {{")
        cs += [f"internal enum {family} : int", "{"]
        for name, code in sorted(statuses.items(), key=lambda pair: pair[1]):
            rust.append(f"    {name} = {code},")
            cs.append(f"    {name} = {code},")
        rust += ["}", ""]
        cs += ["}", ""]
    for name, fields in sorted(spec["records"].items()):
        offsets, size, alignment = layout(fields, spec['records'])
        rust += ["#[repr(C)]", "#[derive(Clone, Copy)]", f"pub(crate) struct {name} {{"]
        cs += [f"[StructLayout(LayoutKind.Explicit, Size = {size})]", f"internal struct {name}", "{"]
        for (scalar, field), offset in zip(fields, offsets):
            rust.append(f"    pub(crate) {field}: {scalar},")
            managed_type = SCALARS[scalar][0] if scalar in SCALARS else scalar
            cs.append(f"    [FieldOffset({offset})] internal {managed_type} {pascal(field)};")
        rust += ["}", "const _: () = {",
                 f"    assert!(core::mem::size_of::<{name}>() == {size});",
                 f"    assert!(core::mem::align_of::<{name}>() == {alignment});"]
        rust += [f"    assert!(core::mem::offset_of!({name}, {field}) == {pos});"
                 for (_, field), pos in zip(fields, offsets)]
        rust += ["};", ""]
        cs += ["}", ""]
    if any(row["shape"] == "interest_word" for row in service_rows(spec)):
        rust += ["#[repr(u32)]",
                 '#[allow(dead_code, reason = "Shared managed/native ABI values; not all are constructed in Rust")]',
                 "pub(crate) enum EventSlot {"]
        cs += ["internal enum EventSlot : uint", "{"]
        for position, row in enumerate(spec["notifications"]):
            if "payload" not in row or not row.get("publishes_interest", True):
                continue
            rust.append(f"    {row['name']} = {position},")
            cs.append(f"    {row['name']} = {position},")
        rust += ["}", ""]
        cs += ["}", ""]
    for key, table, rows in (("notifications", "Events", spec["notifications"]), ("services", "Services", service_rows(spec))):
        rust += ["#[repr(C)]", "#[derive(Clone, Copy, Default)]", f"pub(crate) struct {table} {{",
                 "    pub(crate) bytes: u32,", "    pub(crate) major: u32,"]
        cs += ["[StructLayout(LayoutKind.Sequential)]", f"internal unsafe struct {table}", "{",
               "    internal uint Bytes;", "    internal uint Major;"]
        for row in rows:
            if row.get("shape") in {"owner_proof", "owner_notification"}:
                ra, ca = "", ""
            elif row.get("shape") in STAGED_DECISIONS:
                ra = f'*const {row["input"]}, *mut {row["proposal"]}'
                ca = f'{row["input"]}*, {row["proposal"]}*'
                if row["shape"] == "staged_decision_utf8":
                    ra = f'*const {row["input"]}, *const u8, i32, *mut {row["proposal"]}'
                    ca = f'{row["input"]}*, byte*, int, {row["proposal"]}*'
                elif row["shape"] == "staged_decision_i32_utf8":
                    ra = f'*const {row["input"]}, i32, *const u8, i32, *mut {row["proposal"]}'
                    ca = f'{row["input"]}*, int, byte*, int, {row["proposal"]}*'
            elif row.get("shape") in {"borrowed_utf8", "filtered_borrowed_utf8"}:
                ra = f'*const {row["payload"]}, *const u8'
                ca = f'{row["payload"]}*, byte*'
            elif row.get("shape") == "filtered_borrowed_rows":
                ra = f'*const {row["payload"]}, *const {row["row_payload"]}'
                ca = f'{row["payload"]}*, {row["row_payload"]}*'
            elif row.get("shape") == "borrowed_utf8_pair":
                ra = f'*const {row["payload"]}, *const u8, *const u8'
                ca = f'{row["payload"]}*, byte*, byte*'
            elif key == "notifications":
                ra, ca = f'*const {row["payload"]}', f'{row["payload"]}*'
            elif row["shape"] == "read":
                ra, ca = f'{row["handle"]}, *mut {row["result"]}', f'{row["handle"]}, {row["result"]}*'
            elif row["shape"] == "identity_read":
                ra, ca = f'i32, u64, *mut {row["result"]}', f'int, ulong, {row["result"]}*'
            elif row["shape"] == "list_read":
                ra, ca = f'*mut {row["result"]}, i32, *mut i32', f'{row["result"]}*, int, int*'
            else:
                ra, ca = "u32, u64", "uint, ulong"
            rust_args = "*mut c_void" + (", " + ra if ra else "")
            cs_args = "nint" + (", " + ca if ca else "")
            rust.append(f'    pub(crate) {snake(row["name"])}: Option<unsafe extern "C" fn({rust_args}) -> i32>,')
            cs.append(f'    internal delegate* unmanaged[Cdecl]<{cs_args}, int> {row["name"]};')
        rust += ["}", "const _: () = {", f"    assert!(core::mem::size_of::<{table}>() == {8 + 8 * len(rows)});"]
        rust += [f'    assert!(core::mem::offset_of!({table}, {snake(row["name"])}) == {8 + 8 * i});'
                 for i, row in enumerate(rows)]
        required_rust = [f'self.{snake(row["name"])}.is_some()' for row in rows if row["required"]]
        required_cs = [f'{row["name"]} != null' for row in rows if row["required"]]
        rust.append("};")
        if required_rust:
            rust += [f"impl {table} {{", "    pub(crate) fn has_required(&self) -> bool {",
                     "        " + " && ".join(required_rust), "    }", "}"]
        rust.append("")
        cs += [f'    internal const uint ContractMajor = {spec["major"]};',
               "    internal readonly bool HasRequired => " + (" && ".join(required_cs) or "true") + ";", "}", ""]
    offers = event_offers(spec)
    if offers:
        rust += ["impl Events {"]
        for name, (end, members) in offers.items():
            rust += [f"    pub(crate) fn has_{snake(name)}_offer(&self) -> bool {{",
                     f"        self.bytes >= {end}"]
            rust += [f"            && self.{snake(member)}.is_some()" for member in members]
            rust += ["    }"]
        rust += ["}", ""]
    major = spec["major"]
    rp += ["pub(crate) fn services() -> Services {", "    Services {",
           f"        bytes: core::mem::size_of::<Services>() as u32,", f"        major: {major},"]
    for row in service_rows(spec):
        module = "interest" if row["shape"] == "interest_word" else "reads"
        rp.append(f'        {snake(row["name"])}: Some(super::{module}::{snake(row["name"])}),')
    rp += ["    }", "}", ""]
    cp += ["    internal static Events Create() => new()", "    {", "        Bytes = (uint)sizeof(Events),",
           f"        Major = {major},"]
    for row in spec["notifications"]:
        target = "null" if row.get("shape") in STAGED_DECISIONS else f'&GameIngress.{row["name"]}'
        cp.append(f'        {row["name"]} = {target},')
    cp += ["    };"]
    for name, (end, members) in offers.items():
        cp += ["", f"    internal static nuint Offer{name}(ref Events events, bool enabled, nuint capacity)",
               "    {", f"        if (enabled && capacity >= {end}) return {end};"]
        cp += [f"        events.{member} = null;" for member in members]
        cp += ["        return 0;", "    }"]
    cp += ["}", ""]
    return {name: "\n".join(lines).encode("utf-8") for name, lines in
            (("wire.rs", rust), ("Wire.cs", cs), ("provider.rs", rp), ("EventProvider.cs", cp))}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("contract", type=Path)
    parser.add_argument("destination", type=Path, help="repository root, or staging directory with --flat")
    parser.add_argument("--flat", action="store_true", help="emit to a separate directory for an experimental schema")
    parser.add_argument("--previous", type=Path, help="published same-major contract to preserve")
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--check", action="store_true")
    group.add_argument("--write", action="store_true")
    args = parser.parse_args()
    spec = read(args.contract)
    if args.previous:
        check_extension(read(args.previous), spec)
    files = outputs(spec)
    for name, content in files.items():
        path = args.destination / (name if args.flat else CONSUMERS[name])
        if args.check:
            require(path.read_bytes() == content, f"stale {name}")
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(content)


if __name__ == "__main__":
    main()
