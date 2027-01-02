"""Writes the licenses of the packaged libraries: python -I tools/egg/notices.py <target> <output file>"""

import json
import os
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
NUGET = Path(os.environ.get("NUGET_PACKAGES") or Path.home() / ".nuget/packages")
NAME = re.compile(r"^(LICEN[CS]E|COPYING|COPYRIGHT|NOTICE|UNLICENSE)(?:$|[-_.])", re.IGNORECASE)
APACHE = "Apache License 2.0"

# What these ship no text for is in the folder licenses, taken from their repositories.
WITHOUT_TEXT = {
    "destruct-drop": "destruct-drop",
    "destruct-drop-derive": "destruct-drop",
    "dlopen2": "dlopen2",
    "dlopen2_derive": "dlopen2",
}
# The LabAPI bridge has Harmony inside, and Harmony has the three below it. The schema extractor has Mono.Cecil.
DOTNET = [
    ("Harmony 2.4.2", "MIT", NUGET / "lib.harmony/2.4.2/LICENSE"),
    ("MonoMod", "MIT", HERE / "licenses/MonoMod.txt"),
    ("Mono.Cecil 0.11.6", "MIT", HERE / "licenses/Mono.Cecil.txt"),
    ("Iced", "MIT", HERE / "licenses/Iced.txt"),
    ("YamlDotNet 11.0.1 and 18.1.2", "MIT", NUGET / "yamldotnet/11.0.1/LICENSE.txt"),
]


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8-sig", errors="replace").replace("\r\n", "\n").strip("\n")


def linked_crates(target: str) -> list[dict]:
    """The crates from outside the workspace that the server is built from, without build tools."""
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target], cwd=ROOT))
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node["deps"] for node in metadata["resolve"]["nodes"]}
    pending = [id for id, package in packages.items() if package["name"] == "slrusted" and not package["source"]]
    linked = set()
    while pending:
        id = pending.pop()
        if id not in linked:
            linked.add(id)
            pending += [dep["pkg"] for dep in nodes[id] if any(kind["kind"] is None for kind in dep["dep_kinds"])]
    return sorted((packages[id] for id in linked if packages[id]["source"]), key=lambda p: (p["name"], p["version"]))


def crate_texts(crate: dict) -> list[str]:
    folder = Path(crate["manifest_path"]).parent
    files = {entry for entry in folder.iterdir() if entry.is_file() and NAME.match(entry.name)}
    if crate["license_file"]:
        files.add(folder / crate["license_file"])
    files = files or set((folder / "LICENSES").glob("*.txt"))
    if not files and crate["name"] in WITHOUT_TEXT:
        files = {HERE / "licenses" / f"{WITHOUT_TEXT[crate['name']]}.txt"}
    if files:
        return [read(file) for file in sorted(files)]
    # The text of this license is the same for everybody.
    if "Apache-2.0" in (crate["license"] or ""):
        return [APACHE]
    raise SystemExit(f"{crate['name']} {crate['version']} has no license text; add it to tools/egg/licenses")


def zig_lib() -> Path:
    found = re.search(r'"?lib_dir"?\s*[:=]\s*"([^"]+)"', subprocess.check_output(["zig", "env"], text=True))
    if not found:
        raise SystemExit("zig env names no lib_dir")
    return Path(found[1])


def main() -> None:
    target, output = sys.argv[1], Path(sys.argv[2])
    windows = "windows" in target
    # The Windows package has nothing of .NET, but the C library that zig links into the program.
    others = [("MinGW-w64 runtime", "see below", zig_lib() / "libc/mingw/COPYING")] if windows else DOTNET
    entries = [(name, license, [read(path)]) for name, license, path in others]
    for crate in linked_crates(target):
        authors = f", by {', '.join(crate['authors'])}" if crate["authors"] else ""
        authors = re.sub(r"\s*<[^>]*>", "", authors)
        entries.append((f"{crate['name']} {crate['version']}{authors}", crate["license"] or "see below",
                        crate_texts(crate)))
    apache = next(text for _, _, texts in entries for text in texts
                  if text.lstrip().startswith("Apache License") and "END OF TERMS AND CONDITIONS" in text)

    users: dict[str, list[str]] = {}
    for name, _, texts in entries:
        for text in texts:
            users.setdefault(apache if text == APACHE else text, []).append(name)
    line = "=" * 80
    dotnet = "" if windows else " Those of .NET are in package/dotnet."
    parts = [f"Libraries in this package and their licenses.{dotnet}\n"
             "The server also holds the Rust standard library (MIT OR Apache-2.0) and SQLite (public domain).\n",
             "\n".join(f"{name}: {license}" for name, license, _ in entries) + "\n"]
    parts += [f"{line}\n" + "\n".join(names) + f"\n{line}\n\n{text}\n" for text, names in users.items()]
    output.write_text("\n".join(parts), encoding="utf-8", newline="\n")


main()
