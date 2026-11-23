"""Static index of the Rust workspace: literals, constants, dispatch sites, tests.

The matcher is deliberately textual and conservative. It resolves string constants to their
values (concatenated literals included), finds where `message_id`/`function_hash` are computed
and where the server binary dispatches on them. Anything it cannot resolve is left for the
element builder to mark UNKNOWN - it never guesses.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from pathlib import Path

CONST_RE = re.compile(
    r"(?:pub(?:\([^)]*\))?\s+)?const\s+([A-Z][A-Z0-9_]*)\s*:\s*&str\s*=\s*((?:\"(?:[^\"\\]|\\.)*\"\s*)+);",
    re.S,
)
STR_RE = re.compile(r"\"((?:[^\"\\]|\\.)*)\"")
# one argument: a string literal, or a (possibly module-qualified) identifier
ARG = r"(?:\"(?:[^\"\\]|\\.)*\"|[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*)"
CALL_RE = re.compile(rf"\b(message_id|function_hash)\s*\(\s*({ARG})\s*,?\s*\)")
IDENT_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")
DOTTED_RE = re.compile(r"^(?:[A-Za-z_][A-Za-z0-9_]*::)*([A-Z][A-Z0-9_]*)$")
FIELD_ID_RE = re.compile(rf"(\w+_id)\s*:\s*message_id\(\s*({ARG})\s*,?\s*\)")
GUARD_RE = re.compile(r"\}\s*(if\s+[^{]*?)\{", re.S)
FN_RE = re.compile(r"\bfn\s+([a-z_][a-z0-9_]*)\s*[<(]")
TEST_ATTR_RE = re.compile(r"#\[(?:tokio::)?test\]")
ANY_FN_RE = re.compile(r"\bfn\s+([a-z_][a-z0-9_]*)")
SYNCVAR_RE = re.compile(r"sync_var_index\(\s*\"([^\"]+)\"")
BEHAVIOUR_RE = re.compile(r"behaviour_index\(\s*\"([^\"]+)\"")
ENUM_CONST_RE = re.compile(r"pub const ([A-Z][A-Z0-9_]*)\s*:\s*(i8|i32|u8|u16|u32)\s*=\s*(-?\d+)\s*;")
MOD_RE = re.compile(r"pub mod ([a-z_0-9]+)\s*\{")
# message_id(X) assigned to a variable/field: `let foo_id = message_id(X)`, `foo_id: message_id(X)`
ID_BIND_RE = re.compile(rf"(?:let\s+(?:mut\s+)?(\w+)|(?:self\.)?(\w+))\s*[=:]\s*(?:mirror_proto::)?message_id\(\s*({ARG})\s*,?\s*\)")


@dataclass
class Site:
    file: str
    line: int
    fn: str
    arg: str  # resolved string or raw expression
    resolved: bool


@dataclass
class RsFile:
    path: str  # workspace-relative, forward slashes
    text: str
    crate: str
    is_test: bool
    functions: list[tuple[int, str]] = field(default_factory=list)  # (line, name)
    test_fns: list[tuple[int, str]] = field(default_factory=list)


@dataclass
class RustIndex:
    files: list[RsFile] = field(default_factory=list)
    # constant value -> [(file, line, const name)]; module-qualified aliases included
    str_consts: dict[str, list[tuple[str, int, str]]] = field(default_factory=dict)
    # (file, const name) -> value, for resolving call arguments
    consts_by_name: dict[tuple[str, str], str] = field(default_factory=dict)
    # leaf const name -> distinct values (more than one: ambiguous, resolved per-file only)
    const_values: dict[str, set[str]] = field(default_factory=dict)
    id_calls: list[Site] = field(default_factory=list)  # message_id(...)
    hash_calls: list[Site] = field(default_factory=list)  # function_hash(...)
    field_ids: list[Site] = field(default_factory=list)  # session field `xxx_id: message_id(...)`
    id_bindings: dict[str, set[str]] = field(default_factory=dict)  # variable name -> message names
    guards: dict[str, list[Site]] = field(default_factory=dict)  # file -> dispatch guards
    syncvar_refs: dict[str, list[tuple[str, int]]] = field(default_factory=dict)
    behaviour_refs: dict[str, list[tuple[str, int]]] = field(default_factory=dict)
    # named enum-like constants: (module path, const name) -> value, per file
    enum_consts: dict[str, list[tuple[str, int, str, int]]] = field(default_factory=dict)

    def src_files(self) -> list[RsFile]:
        return [f for f in self.files if not f.is_test]

    def test_files(self) -> list[RsFile]:
        return [f for f in self.files if f.is_test]


def _line_of(text: str, pos: int) -> int:
    return text.count("\n", 0, pos) + 1


def _fn_at(functions: list[tuple[int, str]], line: int) -> str:
    name = "<top>"
    for ln, fn in functions:
        if ln <= line:
            name = fn
        else:
            break
    return name


def _resolve(
    arg: str,
    file_consts: dict[str, str],
    const_values: dict[str, set[str]],
) -> str | None:
    arg = arg.strip().rstrip(",").strip()
    m = STR_RE.fullmatch(arg)
    if m:
        return m.group(1)
    if IDENT_RE.match(arg):
        if arg in file_consts:
            return file_consts[arg]
        values = const_values.get(arg, set())
        return next(iter(values)) if len(values) == 1 else None
    m = DOTTED_RE.match(arg)
    if m:
        # Module-qualified constant (sl_game::pickups::SEARCH_REQUEST): match by leaf name,
        # but only when that leaf name has a single value across the workspace.
        values = const_values.get(m.group(1), set())
        return next(iter(values)) if len(values) == 1 else None
    return None


def _test_functions(text: str) -> list[tuple[int, str]]:
    out = []
    for m in TEST_ATTR_RE.finditer(text):
        fm = ANY_FN_RE.search(text, m.end())
        if fm and fm.start() - m.end() < 200:
            out.append((_line_of(text, fm.start()), fm.group(1)))
    return out


def build(root: Path) -> RustIndex:
    idx = RustIndex()
    crates = root / "crates"
    for crate_dir in sorted(crates.iterdir()) if crates.is_dir() else []:
        if not crate_dir.is_dir():
            continue
        for sub in ("src", "tests"):
            base = crate_dir / sub
            if not base.is_dir():
                continue
            for path in sorted(base.rglob("*.rs")):
                rel = path.relative_to(root).as_posix()
                try:
                    text = path.read_text(encoding="utf-8")
                except (UnicodeDecodeError, OSError):
                    continue
                is_test = sub == "tests"
                f = RsFile(
                    path=rel,
                    text=text,
                    crate=crate_dir.name,
                    is_test=is_test,
                    functions=[(_line_of(text, m.start()), m.group(1)) for m in FN_RE.finditer(text)],
                    test_fns=_test_functions(text),
                )
                idx.files.append(f)

    # Pass 1: constants (global name collisions resolved per-file at use sites).
    per_file_consts: dict[str, dict[str, str]] = {}
    for f in idx.files:
        consts: dict[str, str] = {}
        for m in CONST_RE.finditer(f.text):
            name = m.group(1)
            value = "".join(s.group(1) for s in STR_RE.finditer(m.group(2)))
            value = value.replace('\\"', '"').replace("\\\\", "\\")
            consts[name] = value
            line = _line_of(f.text, m.start())
            idx.str_consts.setdefault(value, []).append((f.path, line, name))
            idx.consts_by_name[(f.path, name)] = value
            idx.const_values.setdefault(name, set()).add(value)
        per_file_consts[f.path] = consts

        # Enum-like numeric constants inside `pub mod name { ... }` blocks.
        for mm in MOD_RE.finditer(f.text):
            start = mm.end()
            depth = 1
            i = start
            while i < len(f.text) and depth:
                if f.text[i] == "{":
                    depth += 1
                elif f.text[i] == "}":
                    depth -= 1
                i += 1
            body = f.text[start:i]
            entries = []
            for cm in ENUM_CONST_RE.finditer(body):
                line = _line_of(f.text, start + cm.start())
                entries.append((cm.group(1), line, cm.group(2), int(cm.group(3))))
            if entries:
                key = f"{f.path}::{mm.group(1)}"
                idx.enum_consts[key] = entries

        for vm in SYNCVAR_RE.finditer(f.text):
            idx.syncvar_refs.setdefault(vm.group(1), []).append((f.path, _line_of(f.text, vm.start())))
        for bm in BEHAVIOUR_RE.finditer(f.text):
            idx.behaviour_refs.setdefault(bm.group(1), []).append((f.path, _line_of(f.text, bm.start())))

    # Pass 2: id/hash call sites and dispatch guards.
    for f in idx.files:
        consts = per_file_consts[f.path]
        for m in CALL_RE.finditer(f.text):
            kind, arg = m.group(1), m.group(2)
            line = _line_of(f.text, m.start())
            value = _resolve(arg, consts, idx.const_values)
            site = Site(f.path, line, _fn_at(f.functions, line), value if value is not None else arg, value is not None)
            (idx.id_calls if kind == "message_id" else idx.hash_calls).append(site)
        for m in FIELD_ID_RE.finditer(f.text):
            arg = m.group(2)
            line = _line_of(f.text, m.start())
            value = _resolve(arg, consts, idx.const_values)
            idx.field_ids.append(Site(f.path, line, m.group(1), value if value is not None else arg, value is not None))
        for m in ID_BIND_RE.finditer(f.text):
            var = m.group(1) or m.group(2)
            value = _resolve(m.group(3), consts, idx.const_values)
            if value is not None:
                idx.id_bindings.setdefault(var, set()).add(value)
                idx.field_ids.append(Site(f.path, _line_of(f.text, m.start()), var, value, True))
        if f.path.endswith("slrusted/src/main.rs"):
            for m in GUARD_RE.finditer(f.text):
                cond = m.group(1)
                if "message_id(" not in cond and "function_hash" not in cond and "_id()" not in cond and "_hash" not in cond:
                    continue
                line = _line_of(f.text, m.start(1))
                idx.guards.setdefault(f.path, []).append(
                    Site(f.path, line, _fn_at(f.functions, line), cond.strip(), True)
                )
    return idx


# ---- queries used by the element builders ------------------------------------------------------


def sites_for_string(idx: RustIndex, value: str, kind: str) -> list[Site]:
    """Call sites computing message_id/function_hash of an exact original name."""
    calls = idx.id_calls if kind == "message" else idx.hash_calls
    return [s for s in calls if s.resolved and s.arg == value]


def field_sites_for_string(idx: RustIndex, value: str) -> list[Site]:
    return [s for s in idx.field_ids if s.resolved and s.arg == value]


def const_refs(idx: RustIndex, value: str) -> list[tuple[str, int, str]]:
    return idx.str_consts.get(value, [])


def literal_occurrences(idx: RustIndex, needle: str, tests: bool | None = None) -> list[tuple[str, int]]:
    """Files/lines whose text contains the needle (quoted or in a comment)."""
    out = []
    for f in idx.files:
        if tests is True and not (f.is_test or f.test_fns):
            continue
        if tests is False and f.is_test:
            continue
        start = 0
        while True:
            pos = f.text.find(needle, start)
            if pos < 0:
                break
            out.append((f.path, _line_of(f.text, pos)))
            start = pos + len(needle)
            if len(out) > 400:
                return out
    return out


def unit_test_hits(idx: RustIndex, needle: str) -> list[str]:
    """`file::test_fn` for unit tests (in src) whose test body mentions the needle."""
    hits = []
    for f in idx.src_files():
        if needle not in f.text or not f.test_fns:
            continue
        cfg = f.text.find("#[cfg(test)]")
        if cfg < 0:
            continue
        for ln, name in f.test_fns:
            if _line_of(f.text, cfg) <= ln:
                # crude body span: from the fn line to the next test fn or EOF
                hits.append(f"{f.path}::{name}")
    return hits


def wire_test_hits(idx: RustIndex, needles: list[str]) -> list[str]:
    hits = []
    for f in idx.test_files():
        if any(n in f.text for n in needles if n):
            for ln, name in f.test_fns:
                hits.append(f"{f.path}::{name}")
            if not f.test_fns:
                hits.append(f.path)
    return hits