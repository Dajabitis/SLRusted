"""Canonical source inputs for the portable SDK and managed Developer Tools.

The native Host and generated Counter are not enabled by this policy.
The SDK, ManifestTool, Inventory and Analyzer use the portable source policy.
This module never rewrites assemblies.
"""
from __future__ import annotations

import argparse
import hashlib
import io
import json
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys

ANALYZER_PROJECT = "slforge/analyzers/SLForge.Analyzers/SLForge.Analyzers.csproj"
ANALYZER_ADDITIONAL_FILES = ("AnalyzerReleases.Shipped.md", "AnalyzerReleases.Unshipped.md")
ANALYZER_AUTO_INCLUDE_PACKAGE = "Microsoft.CodeAnalysis.Analyzers/3.3.4"
ANALYZER_AUTO_INCLUDE_TARGET = "buildTransitive/Microsoft.CodeAnalysis.Analyzers.targets"
ANALYZER_AUTO_INCLUDE_SHA256 = "8c4009b9cadc81d41948fee9b06265b6c5a539084c1427c4c1e790f2ddedfc1f"
PROJECTS = frozenset({
    ANALYZER_PROJECT,
    "slforge/SLForge.SDK/SLForge.SDK.csproj",
    "slforge/SLForge.ManifestTool/SLForge.ManifestTool.csproj",
    "tools/slforge-inventory/SLForge.Inventory.csproj",
})
SOURCE_PATHS = (
    "slforge/global.json", "slforge/SLForge.SDK", "slforge/SLForge.ManifestTool",
    "slforge/ManifestFormat", "tools/slforge-inventory",
    "slforge/analyzers/SLForge.Analyzers",
    "tools/build/portable_managed.py", "slforge/build/ReproduciblePortable.targets",
)
TARGETS = "slforge/build/ReproduciblePortable.targets"
SCRIPT = "tools/build/portable_managed.py"


class PortableBuildError(RuntimeError):
    pass


def require(condition: bool, message: str) -> None:
    if not condition:
        raise PortableBuildError(message)


def git_bytes(repo: Path, *args: str) -> bytes:
    return subprocess.check_output(["git", *args], cwd=repo)


def blob_id(data: bytes, length: int) -> str:
    digest = hashlib.sha1() if length == 40 else hashlib.sha256()
    require(length in (40, 64), "unsupported Git object id")
    digest.update(f"blob {len(data)}\0".encode("ascii"))
    digest.update(data)
    return digest.hexdigest()


def portable_path(name: str) -> PurePosixPath:
    path = PurePosixPath(name)
    require(bool(path.parts) and not path.is_absolute() and name == path.as_posix()
            and not any(part in ("", ".", "..") or part.endswith((" ", ".")) for part in path.parts)
            and not any(c in name for c in '\\:<>"|?*')
            and not any(ord(c) < 32 or ord(c) == 127 for c in name)
            and not any(re.fullmatch(r"(?:CON|PRN|AUX|NUL|COM[1-9¹²³]|LPT[1-9¹²³])",
                                     part.split(".", 1)[0], re.IGNORECASE) for part in path.parts),
            f"unsafe portable source path: {name!r}")
    return path


def tracked_roster(repo: Path, commit: str) -> dict[str, str]:
    roster = {}
    folded = set()
    for row in git_bytes(repo, "ls-tree", "-rz", commit, "--", *SOURCE_PATHS).split(b"\0"):
        if not row:
            continue
        meta, name = row.split(b"\t", 1)
        mode, kind, oid = meta.decode("ascii").split()
        path = name.decode("utf-8", errors="strict")
        portable_path(path)
        require(any(path == selected or path.startswith(selected + "/") for selected in SOURCE_PATHS),
                f"unexpected portable source outside selection: {path}")
        require(kind == "blob" and mode in ("100644", "100755"),
                f"non-ordinary portable source: {path}")
        require(re.fullmatch(r"(?:[0-9a-f]{40}|[0-9a-f]{64})", oid) is not None,
                f"noncanonical Git object id: {oid}")
        require(path.casefold() not in folded, f"portable source name collision: {path}")
        folded.add(path.casefold())
        roster[path] = oid
    require(PROJECTS.issubset(roster) and {TARGETS, SCRIPT, "slforge/global.json"}.issubset(roster),
            "portable source roster is incomplete")
    return roster


def read_batch_blobs(raw: bytes, requested: list[str]) -> dict[str, bytes]:
    """Strictly parse raw cat-file --batch; never ask Git for filtered contents."""
    require(len(requested) == len(set(requested)), "duplicate requested Git blob")
    stream = io.BytesIO(raw)
    blobs = {}
    for oid in requested:
        header = stream.readline()
        match = re.fullmatch(rb"([0-9a-f]{40}|[0-9a-f]{64}) blob (0|[1-9][0-9]{0,19})\n", header)
        require(match is not None, f"missing or malformed raw Git blob header: {oid}")
        require(match[1].decode("ascii") == oid, f"wrong or duplicate raw Git blob: {oid}")
        size = int(match[2])
        # Check available bytes before requesting a possibly malformed length.
        require(size < len(raw) - stream.tell(), f"truncated raw Git blob: {oid}")
        data = stream.read(size)
        require(len(data) == size and stream.read(1) == b"\n", f"truncated raw Git blob: {oid}")
        require(blob_id(data, len(oid)) == oid, f"Git blob mismatch: {oid}")
        blobs[oid] = data
    require(not stream.read(1), "extra or duplicate raw Git blob data")
    return blobs


def canonical_snapshot(repo: Path, destination: Path, commit: str) -> Path:
    """Extract exact Git blobs, not checkout-dependent CRLF, into a new tree."""
    require(not destination.exists(), "portable snapshot must be fresh")
    require(git_bytes(repo, "rev-parse", "HEAD").decode().strip() == commit,
            "portable snapshot commit no longer matches checkout HEAD")
    roster = tracked_roster(repo, commit)
    # git archive can apply working-tree EOL conversion. Use raw object IDs,
    # with neither --filters nor --textconv, and verify every returned object.
    requested = list(dict.fromkeys(roster.values()))
    raw = subprocess.check_output(["git", "cat-file", "--batch"], cwd=repo,
                                  input=("\n".join(requested) + "\n").encode("ascii"))
    blobs = read_batch_blobs(raw, requested)
    require(set(blobs) == set(roster.values()), "portable raw blob roster differs from Git tree")
    destination.mkdir(parents=True)
    for name, oid in roster.items():
        target = destination.joinpath(*portable_path(name).parts)
        target.parent.mkdir(parents=True, exist_ok=True)
        with target.open("xb") as stream:
            stream.write(blobs[oid])
        require(target.stat().st_nlink == 1 and not target.is_symlink()
                and blob_id(target.read_bytes(), len(oid)) == oid,
                f"portable source write verification failed: {name}")
    return destination.resolve(strict=True)


def portable_arguments(snapshot: Path, project: str, commit: str, receipt_dir: Path) -> list[str]:
    require(project in PROJECTS, f"non-portable build project: {project}")
    require((snapshot / project).is_file() and (snapshot / TARGETS).is_file(),
            "portable snapshot is incomplete")
    receipt_dir.mkdir(parents=True, exist_ok=False)
    return [
        f"-p:DirectoryBuildTargetsPath={snapshot / TARGETS}",
        "-p:SLForgePortableBuild=true", f"-p:SLForgePortableRoot={snapshot}",
        f"-p:SLForgePortableScript={snapshot / SCRIPT}", f"-p:SLForgePortablePython={sys.executable}",
        f"-p:SLForgePortableReceiptDir={receipt_dir.resolve(strict=True)}",
        "-p:Deterministic=true", "-p:DebugType=portable", "-p:UseSharedCompilation=false",
        f"-p:PathMap={snapshot}=/_/src", f"-p:SourceRevisionId={commit}",
    ]


def portable_environment(env: dict[str, str]) -> dict[str, str]:
    return dict(env, DOTNET_CLI_UI_LANGUAGE="en-US", MSBUILDDISABLENODEREUSE="1")


def lf_bytes(raw: bytes) -> bytes:
    raw.decode("utf-8-sig", errors="strict")
    result = raw.replace(b"\r\n", b"\n")
    require(b"\r" not in result, "generated source contains bare CR")
    return result


def normalize_generated(snapshot: Path, project_dir: Path, obj: Path, receipt_dir: Path,
                        files: list[tuple[Path, bool]]) -> None:
    """Normalize only actual standard generated C# inputs in a fresh obj tree."""
    snapshot, project_dir, obj, receipt_dir = [p.resolve(strict=True) for p in
                                             (snapshot, project_dir, obj, receipt_dir)]
    require(snapshot in project_dir.parents and project_dir in obj.parents,
            "generated source outside portable project")
    require(receipt_dir != snapshot and snapshot not in receipt_dir.parents,
            "portable generated receipt inside source tree")
    plans = []
    for name, required in files:
        if not str(name) or str(name) == ".":
            require(not required, "missing required generated source")
            continue
        path = project_dir / name if not name.is_absolute() else name
        if not path.exists():
            require(not required, f"missing required generated source: {path.name}")
            continue
        require(path.is_file() and not path.is_symlink() and path.stat().st_nlink == 1
                and path.resolve(strict=True) == path.absolute() and path.parent.resolve() == obj
                and path.suffix == ".cs", f"unsafe generated source: {path}")
        require(path not in {p for p, _, _ in plans}, f"duplicate generated source: {path.name}")
        raw = path.read_bytes()
        plans.append((path, raw, lf_bytes(raw)))
    require(plans, "no standard generated inputs were found")
    rows = []
    for path, raw, data in plans:
        if raw != data:
            path.write_bytes(data)
        require(path.read_bytes() == data, f"generated input write failed: {path.name}")
        rows.append({"path": path.relative_to(snapshot).as_posix(),
                     "original_sha256": hashlib.sha256(raw).hexdigest(),
                     "canonical_sha256": hashlib.sha256(data).hexdigest()})
    with (receipt_dir / f"{project_dir.name}.generated.json").open("x", encoding="utf-8", newline="\n") as stream:
        json.dump(rows, stream, indent=2, sort_keys=True)
        stream.write("\n")


def analyzer_package_receipt(package_dir: Path, receipt_dir: Path) -> None:
    """Pin the exact imported package target responsible for auto-includes before Csc."""
    path = package_dir / ANALYZER_AUTO_INCLUDE_TARGET
    require(path.is_file() and not path.is_symlink() and path.stat().st_nlink == 1,
            "Analyzer auto-Include package target missing or nonordinary")
    require(hashlib.sha256(path.read_bytes()).hexdigest() == ANALYZER_AUTO_INCLUDE_SHA256,
            "Analyzer auto-Include package target differs from qualified input")
    with (receipt_dir / "SLForge.Analyzers.package.json").open("x", encoding="utf-8", newline="\n") as stream:
        json.dump({"package": ANALYZER_AUTO_INCLUDE_PACKAGE, "target": ANALYZER_AUTO_INCLUDE_TARGET,
                   "sha256": ANALYZER_AUTO_INCLUDE_SHA256, "local_target": str(path.resolve(strict=True))},
                  stream, sort_keys=True)
        stream.write("\n")


def portable_receipt(repo: Path, snapshot: Path, commit: str, receipt_dir: Path,
                     project: str) -> dict:
    for relative, oid in tracked_roster(repo, commit).items():
        path = snapshot / relative
        require(path.is_file() and not path.is_symlink() and path.stat().st_nlink == 1
                and blob_id(path.read_bytes(), len(oid)) == oid,
                f"portable tracked source drift: {relative}")
    name = Path(project).parent.name
    generated = json.loads((receipt_dir / f"{name}.generated.json").read_text(encoding="utf-8"))
    for row in generated:
        require(hashlib.sha256((snapshot / row["path"]).read_bytes()).hexdigest()
                == row["canonical_sha256"], f"generated input changed after normalization: {row['path']}")
    paths = []
    for line in (receipt_dir / f"{Path(project).stem}.compile.txt").read_text(encoding="utf-8-sig").splitlines():
        path = Path(line).resolve(strict=True)
        require(snapshot in path.parents and path.is_file() and path.stat().st_nlink == 1,
                f"unexpected Compile receipt source: {line}")
        relative = path.relative_to(snapshot).as_posix()
        paths.append({"path": relative, "sha256": hashlib.sha256(path.read_bytes()).hexdigest()})
    names = [row["path"] for row in paths]
    require(names and len(names) == len(set(names)) and
            names == sorted(names, key=lambda value: value.encode("utf-16-be")),
            "portable Compile receipt is not a unique ordinal source list")
    receipt = {"policy": "canonical-git-generated-lf-ordinal-v1", "project": project,
               "git_commit": commit, "generated": generated, "compile": paths}
    if project == ANALYZER_PROJECT:
        project_dir = (snapshot / project).parent
        # Existing project includes one pair and Microsoft.CodeAnalysis.Analyzers
        # 3.3.4 buildTransitive target auto-includes that same pair. Preserve the
        # actual ordered occurrence contract; the witness pins the package target.
        expected = [(project_dir / name).relative_to(snapshot).as_posix()
                    for name in ANALYZER_ADDITIONAL_FILES] * 2
        actual = []
        rows = []
        roster = tracked_roster(repo, commit)
        for line in (receipt_dir / "SLForge.Analyzers.additional.txt").read_text(
                encoding="utf-8-sig").splitlines():
            original = Path(line)
            path = original.resolve(strict=True)
            require(original.absolute() == path and snapshot in path.parents
                    and path.is_file() and path.stat().st_nlink == 1,
                    f"unsafe Analyzer AdditionalFiles entry: {line}")
            relative = path.relative_to(snapshot).as_posix()
            require(relative in expected and relative in roster,
                    f"unexpected or untracked Analyzer AdditionalFiles entry: {relative}")
            actual.append(relative)
            rows.append({"path": relative, "sha256": hashlib.sha256(path.read_bytes()).hexdigest()})
        require(actual == expected, "Analyzer AdditionalFiles roster/order differs from project contract")
        receipt["additional_files"] = rows
        package = json.loads((receipt_dir / "SLForge.Analyzers.package.json").read_text(encoding="utf-8"))
        local_target = Path(package.pop("local_target", ""))
        require(package == {"package": ANALYZER_AUTO_INCLUDE_PACKAGE, "target": ANALYZER_AUTO_INCLUDE_TARGET,
                            "sha256": ANALYZER_AUTO_INCLUDE_SHA256}, "Analyzer auto-Include package receipt drift")
        require(local_target.is_absolute() and local_target.is_file() and not local_target.is_symlink()
                and local_target.stat().st_nlink == 1 and local_target.resolve(strict=True) == local_target
                and hashlib.sha256(local_target.read_bytes()).hexdigest() == ANALYZER_AUTO_INCLUDE_SHA256,
                "Analyzer auto-Include package target changed during build")
        receipt["additional_auto_include"] = package  # No local package path in the shipped manifest.
    return receipt


def canonical_text(source: Path, destination: Path) -> dict[str, str]:
    """Canonicalize only known produced XML/JSON before inventory hashing."""
    require(source.name in {"SLForge.SDK.xml", "SLForge.ManifestTool.deps.json",
                            "SLForge.ManifestTool.runtimeconfig.json", "SLForge.Inventory.deps.json",
                            "SLForge.Inventory.runtimeconfig.json"},
            f"not a supported portable text output: {source.name}")
    require(source.is_file() and not source.is_symlink(), "non-ordinary portable text output")
    original = source.read_bytes()
    canonical = lf_bytes(original)
    destination.write_bytes(canonical)
    return {"path": source.name, "original_sha256": hashlib.sha256(original).hexdigest(),
            "canonical_sha256": hashlib.sha256(canonical).hexdigest()}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("snapshot", "project", "obj", "receipt", "global-usings", "assembly", "framework"):
        parser.add_argument("--" + name, type=Path, required=True)
    for name in ("global-required", "assembly-required", "framework-required"):
        parser.add_argument("--" + name, default="false")
    parser.add_argument("--analyzer-package-dir", default="")
    args = parser.parse_args()
    import os
    require(os.environ.get("DOTNET_CLI_UI_LANGUAGE") == "en-US", "portable CLI locale is not en-US")
    normalize_generated(args.snapshot, args.project, args.obj, args.receipt,
                        [(args.global_usings, args.global_required.lower() == "true"),
                         (args.assembly, args.assembly_required.lower() == "true"),
                         (args.framework, args.framework_required.lower() == "true")])
    if args.project.name == "SLForge.Analyzers":
        require(bool(args.analyzer_package_dir), "Analyzer package directory not supplied by restored MSBuild graph")
        analyzer_package_receipt(Path(args.analyzer_package_dir), args.receipt)


if __name__ == "__main__":
    main()
