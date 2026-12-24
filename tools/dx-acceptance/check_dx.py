#!/usr/bin/env python3
"""Lightweight static acceptance checks for the SLForge developer-experience tree.

This script reads files only. It does not build, restore, download, load an
assembly, or start a game/server. Run from any directory:

    python -I tools/dx-acceptance/check_dx.py
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parents[2]
TEMPLATE_ROOT = ROOT / "templates" / "plugins"
DOCS_ROOT = ROOT / "docs" / "dx"

EXPECTED_TEMPLATES = {
    "hello-world": "ready",
    "custom-commands": "ready",
    "damage-modifier": "ready",
    "player-events": "ready",
    "scheduler": "ready",
    "configuration": "ready",
    "custom-items": "ready",
    "plugin-services": "ready",
    "custom-roles": "proposed",
}
REQUIRED_FILES = ("template.json", "plugin.json", "Plugin.csproj", "Plugin.cs", "README.md")
META_FIELDS = {
    "schemaVersion", "id", "title", "description", "category",
    "status", "prompt", "placeholders", "notes",
}
MANIFEST_FIELDS = {
    "id", "entryAssembly", "entryType", "apiVersion", "dependencies", "sharedAssemblies",
}
TOKENS = {
    "{{PLUGIN_ID}}", "{{PLUGIN_NAME}}", "{{ROOT_NAMESPACE}}",
    "{{ENTRY_TYPE}}", "{{SDK_PROJECT}}",
}
TOKEN_RE = re.compile(r"\{\{[A-Z_]+\}\}")
DOCS = (
    "README.md", "Getting-Started.md", "Plugin-Lifecycle.md", "Events.md",
    "Commands.md", "Scheduling.md", "Thread-Safety.md", "Configuration.md",
    "Packaging.md", "Migration-EXILED.md", "Migration-LabAPI.md",
)
LINK_RE = re.compile(r"!?\[[^\]]*\]\(([^)]+)\)")


class Checker:
    def __init__(self) -> None:
        self.passed = 0
        self.errors: list[str] = []

    def check(self, condition: bool, label: str) -> bool:
        if condition:
            self.passed += 1
        else:
            self.errors.append(label)
        return condition


def read_json(path: Path, checker: Checker) -> dict | None:
    if not checker.check(path.is_file(), f"missing JSON file: {path.relative_to(ROOT)}"):
        return None
    try:
        value = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeError, json.JSONDecodeError) as error:
        checker.check(False, f"{path.relative_to(ROOT)}: invalid JSON ({error})")
        return None
    checker.check(isinstance(value, dict), f"{path.relative_to(ROOT)}: root must be an object")
    return value if isinstance(value, dict) else None


def check_templates(checker: Checker) -> None:
    actual = {p.name for p in TEMPLATE_ROOT.iterdir() if p.is_dir()}
    checker.check(actual == set(EXPECTED_TEMPLATES), "template directory set differs from the nine expected")

    for template_id, expected_status in EXPECTED_TEMPLATES.items():
        folder = TEMPLATE_ROOT / template_id
        prefix = f"template {template_id}"
        if not checker.check(folder.is_dir(), f"{prefix}: directory missing"):
            continue
        for name in REQUIRED_FILES:
            checker.check((folder / name).is_file(), f"{prefix}: missing {name}")

        meta = read_json(folder / "template.json", checker)
        if meta is not None:
            checker.check(set(meta) == META_FIELDS, f"{prefix}: template.json field set differs")
            checker.check(meta.get("id") == template_id, f"{prefix}: template.json id mismatch")
            checker.check(meta.get("schemaVersion") == 1, f"{prefix}: schemaVersion must be 1")
            checker.check(meta.get("status") == expected_status, f"{prefix}: status must be {expected_status}")
            checker.check(meta.get("placeholders") == sorted(TOKENS) or set(meta.get("placeholders", [])) == TOKENS,
                          f"{prefix}: placeholder list mismatch")
            for field in ("title", "description", "category", "prompt"):
                checker.check(bool(meta.get(field)), f"{prefix}: {field} is empty")

        manifest = read_json(folder / "plugin.json", checker)
        if manifest is not None:
            checker.check(set(manifest) == MANIFEST_FIELDS, f"{prefix}: plugin.json field set differs")
            checker.check(manifest.get("apiVersion") == 2, f"{prefix}: apiVersion must be 2")
            checker.check(manifest.get("id") == "{{PLUGIN_ID}}", f"{prefix}: manifest id must use the plugin-id token")
            checker.check(manifest.get("entryType") == "{{ROOT_NAMESPACE}}.{{ENTRY_TYPE}}",
                          f"{prefix}: entryType must use namespace + entry-type tokens")
            checker.check(manifest.get("entryAssembly") == "{{ENTRY_TYPE}}.dll",
                          f"{prefix}: entryAssembly must be the simple entry type plus .dll")
            checker.check(isinstance(manifest.get("dependencies"), list)
                          and isinstance(manifest.get("sharedAssemblies"), list),
                          f"{prefix}: dependencies/sharedAssemblies must be arrays")

        used: set[str] = set()
        for name in REQUIRED_FILES:
            file_path = folder / name
            if not file_path.is_file():
                continue
            try:
                content = file_path.read_text(encoding="utf-8")
            except UnicodeError as error:
                checker.check(False, f"{prefix}: {name} is not UTF-8 ({error})")
                continue
            tokens = set(TOKEN_RE.findall(content))
            used |= tokens
            checker.check(tokens <= TOKENS, f"{prefix}: {name} has unknown placeholder(s) {sorted(tokens - TOKENS)}")
            checker.check("\ufffd" not in content, f"{prefix}: {name} contains a replacement character")
            if name == "Plugin.cs":
                checker.check(bool(re.search(r"class\s+\{\{ENTRY_TYPE\}\}\s*:\s*\w+", content)),
                              f"{prefix}: no {{ENTRY_TYPE}} class declaration")
                if expected_status == "proposed":
                    checker.check("PROPOSED" in content, f"{prefix}: proposed source lacks a PROPOSED marker")
                else:
                    checker.check("PROPOSED" not in content, f"{prefix}: ready source claims PROPOSED")
            if name == "Plugin.csproj":
                checker.check("<TargetFramework>net10.0</TargetFramework>" in content,
                              f"{prefix}: project does not target net10.0")
                checker.check("<RootNamespace>{{ROOT_NAMESPACE}}</RootNamespace>" in content,
                              f"{prefix}: RootNamespace token not wired")
                checker.check("<AssemblyName>{{ENTRY_TYPE}}</AssemblyName>" in content,
                              f"{prefix}: AssemblyName token not wired")
                checker.check("{{SDK_PROJECT}}" in content, f"{prefix}: SDK project reference missing")
        checker.check(used == TOKENS, f"{prefix}: not all five tokens are used ({sorted(TOKENS - used)})")

        if expected_status == "proposed":
            readme = folder / "README.md"
            if readme.is_file():
                checker.check("PROPOSED" in readme.read_text(encoding="utf-8"),
                              f"{prefix}: README lacks a PROPOSED marker")


def check_docs(checker: Checker) -> None:
    for name in DOCS:
        path = DOCS_ROOT / name
        if not checker.check(path.is_file(), f"docs: missing docs/dx/{name}"):
            continue
        content = path.read_text(encoding="utf-8")
        checker.check(len(content.strip()) > 200, f"docs: {name} is unexpectedly short")
        fences = sum(1 for line in content.splitlines() if line.startswith("```"))
        checker.check(fences % 2 == 0, f"docs: {name} has an unbalanced code fence")

    doc_files = sorted(DOCS_ROOT.rglob("*.md"))
    for path in doc_files:
        content = path.read_text(encoding="utf-8")
        for raw_target in LINK_RE.findall(content):
            target = raw_target.strip().strip("<>").split()[0]
            if target.startswith(("#", "http://", "https://", "mailto:")):
                continue
            path_part = unquote(target.split("#", 1)[0].split("?", 1)[0])
            if not path_part:
                continue
            resolved = (path.parent / path_part).resolve()
            checker.check(resolved.exists(),
                          f"docs: broken link in {path.relative_to(ROOT)} -> {target}")


def check_boundaries(checker: Checker) -> None:
    required = (
        ROOT / "tools" / "slforge-cli" / "slforge.py",
        ROOT / "tools" / "slforge-inspector" / "inspector.py",
        ROOT / "slforge" / "analyzers" / "tools" / "check_analyzers.py",
        ROOT / "docs" / "dx" / "status" / "ARCHITECTURE.md",
    )
    for path in required:
        checker.check(path.is_file(), f"integration: missing {path.relative_to(ROOT)}")

    solution = ROOT / "slforge" / "nextgen" / "SLForge.NextGen.sln"
    if solution.is_file():
        text = solution.read_text(encoding="utf-8")
        checker.check("SLForge.Analyzers" not in text, "integration: analyzer project was added to the production solution")


def main() -> int:
    checker = Checker()
    check_templates(checker)
    check_docs(checker)
    check_boundaries(checker)
    print(f"DX static checks: {checker.passed} passed, {len(checker.errors)} failed")
    for error in checker.errors:
        print(f"FAIL  {error}")
    return 1 if checker.errors else 0


if __name__ == "__main__":
    sys.exit(main())
