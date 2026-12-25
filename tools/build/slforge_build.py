#!/usr/bin/env python3
"""Build and stage the SLForge managed runtime for unified packaging.

The script is intentionally limited to staging. It never creates a release
archive and never updates the git index. It builds from the canonical sources in
this repository (see docs/UNIFIED-BUILD.md) and records the exact commit and ABI
values in ``<out>/manifest.json``.

Windows and Linux examples (run from the repository root):

    python tools/build/slforge_build.py --rid win-x64 \
        --out artifacts/build/win-x64/slforge
    python3 tools/build/slforge_build.py --rid linux-x64 \
        --out artifacts/build/linux-x64/slforge

Layout written to ``--out``:

    host/        SLForge.Host.Game + Loader, Packages, NextGen, SDK, deps and
                 runtimeconfig (framework-dependent component; .NET 8 required)
    nethost/     nethost.dll (win-x64) or libnethost.so (linux-x64)
    sdk/         SLForge.SDK.dll + XML, generated SLForge.Counter.dll,
                 analyzers/SLForge.Analyzers.dll
    manifest.json

The build stops on any ABI mismatch and leaves the previous ``--out`` untouched.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path
from typing import NoReturn

REPO = Path(__file__).resolve().parents[2]
DOTNET_WORKDIR = REPO / "slforge"
sys.path.insert(0, str(Path(__file__).resolve().parent))
from managed_sdk import ManagedSdkError, validate_version
from portable_managed import (ANALYZER_PROJECT as PORTABLE_ANALYZER_PROJECT, COUNTER_PROJECT, PortableBuildError, canonical_snapshot, canonical_text,
                              external_portable_work, portable_arguments, portable_environment, portable_receipt)
# Share the native component runtimeconfig contract with release verification.
sys.path.insert(0, str(REPO / "tools" / "release"))
from package import read_component_runtime
RIDS = ("win-x64", "linux-x64")
NETHOST_FILE = {"win-x64": "nethost.dll", "linux-x64": "libnethost.so"}
HOST_PROJECT = REPO / "slforge" / "greenfield" / "SLForge.Host.Game" / "SLForge.Host.Game.csproj"
SDK_PROJECT = REPO / "slforge" / "SLForge.SDK" / "SLForge.SDK.csproj"
ANALYZER_PROJECT = REPO / "slforge" / "analyzers" / "SLForge.Analyzers" / "SLForge.Analyzers.csproj"
WORKSPACE_VERSION = REPO / "VERSION"
CARGO_TOML = REPO / "Cargo.toml"
GAME_TABLES = REPO / "slforge" / "SLForge.SDK" / "GameTables.g.cs"
ABI_FINGERPRINT = REPO / "crates" / "slforge-host" / "src" / "abi_fingerprint.rs"
PACKAGE_MANIFEST = REPO / "slforge" / "PackageModel" / "PackageManifest.cs"
GENERATED_DIR = REPO / "target" / "slforge-generated"

# Mirror tools/release/package.py so staging cannot smuggle closed data or
# generated local configuration into a package.
FORBIDDEN_PARTS = ("data", "AppData", "slrusted.toml")
FORBIDDEN_NAMES = (
    "central_token_key.json",
    "schema.json",
    "items.json",
    "identities.json",
    "colliders.json",
    "mapgen.json",
    "roles.json",
    "hitbox_poses.json",
)

# The server's native boundary names the managed entry by this exact file name.
HOST_ENTRY = "SLForge.Host.Game.dll"
REQUIRED_HOST_FILES = (
    HOST_ENTRY,
    "SLForge.Host.Game.deps.json",
    "SLForge.Host.Game.runtimeconfig.json",
    "SLForge.Host.Loader.dll",
    "SLForge.Host.Packages.dll",
    "SLForge.SDK.dll",
    "SLForge.NextGen.Contracts.dll",
    "SLForge.NextGen.Runtime.dll",
)


class BuildError(RuntimeError):
    """A deterministic build failure with a user-facing message."""


def say(message: str) -> None:
    print(f"[slforge-build] {message}", flush=True)


def fail(message: str) -> NoReturn:
    raise BuildError(message)


def run(args: list[str], *, env: dict[str, str], capture: bool = False,
        cwd: Path | None = None) -> str:
    say("+ " + " ".join(args))
    # The dotnet CLI resolves global.json from its working directory, not
    # the absolute project path. Keep Rust/generator commands at REPO.
    cwd = DOTNET_WORKDIR if args[0] == "dotnet" else (cwd or REPO)
    if capture:
        completed = subprocess.run(args, cwd=cwd, env=env, text=True,
                                   stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        if completed.returncode != 0:
            print(completed.stdout, end="", file=sys.stderr)
            fail(f"command failed ({completed.returncode}): {' '.join(args)}")
        return completed.stdout
    completed = subprocess.run(args, cwd=cwd, env=env)
    if completed.returncode != 0:
        fail(f"command failed ({completed.returncode}): {' '.join(args)}")
    return ""


def managed_sdk_version(env: dict[str, str], major: int) -> str:
    version = run(["dotnet", "--version"], env=env, capture=True).strip()
    try:
        validate_version(DOTNET_WORKDIR, version)
    except ManagedSdkError as error:
        fail(str(error))
    if not version.startswith(f"{major}."):
        fail(f"SDK {version} does not match target framework major {major}")
    say(f"managed compiler SDK: {version}")
    return version


def build_env() -> dict[str, str]:
    env = os.environ.copy()
    env.setdefault("DOTNET_CLI_TELEMETRY_OPTOUT", "1")
    env.setdefault("DOTNET_NOLOGO", "1")
    path = env.get("PATH", "")
    cargo_bin = Path.home() / ".cargo" / "bin"
    if cargo_bin.is_dir():
        path = str(cargo_bin) + os.pathsep + path
    # Respect the caller-selected dotnet on PATH. Only use the conventional
    # per-user SDK directory if there is no CLI on PATH at all.
    user_dotnet = Path.home() / ".dotnet"
    if shutil.which("dotnet", path=path) is None and user_dotnet.is_dir():
        path = str(user_dotnet) + os.pathsep + path
    env["PATH"] = path
    return env


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def read_version() -> str:
    if not WORKSPACE_VERSION.is_file():
        fail(f"missing product version file: {WORKSPACE_VERSION}")
    version = WORKSPACE_VERSION.read_text(encoding="utf-8").strip()
    if not re.fullmatch(r"[0-9A-Za-z][0-9A-Za-z.+-]*", version):
        fail(f"invalid product version in VERSION: {version!r}")
    cargo = CARGO_TOML.read_text(encoding="utf-8")
    match = re.search(r"(?ms)^\[workspace\.package\]\s*$(.*?)(?=^\[|\Z)", cargo)
    workspace = re.search(r'(?m)^version\s*=\s*"([^"]+)"', match.group(1)) if match else None
    if workspace is None or workspace.group(1) != version:
        fail("VERSION and [workspace.package].version in Cargo.toml differ")
    return version


def git_state() -> tuple[str, bool]:
    try:
        commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=REPO,
                                         text=True).strip()
        status = subprocess.check_output(["git", "status", "--porcelain"], cwd=REPO,
                                         text=True)
    except (OSError, subprocess.CalledProcessError) as error:
        fail(f"git metadata is required for provenance: {error}")
    return commit, bool(status.strip())


def target_framework() -> str:
    text = HOST_PROJECT.read_text(encoding="utf-8")
    match = re.search(r"<TargetFramework>([^<]+)</TargetFramework>", text)
    if not match:
        fail("SLForge.Host.Game.csproj has no TargetFramework")
    return match.group(1).strip()


def export_binary() -> Path:
    cargo_target = Path(os.environ.get("CARGO_TARGET_DIR", REPO / "target"))
    if not cargo_target.is_absolute():
        cargo_target = REPO / cargo_target
    suffix = ".exe" if os.name == "nt" else ""
    return cargo_target / "debug" / f"slforge-export{suffix}"


def parse_abi() -> dict[str, object]:
    tables = GAME_TABLES.read_text(encoding="utf-8")
    generated = ABI_FINGERPRINT.read_text(encoding="utf-8")
    fingerprint = re.search(
        r'pub const ABI_FINGERPRINT: &str = "(fnv1a64:[0-9a-f]{16})";', generated)
    manifest = re.search(r'pub const ABI_MANIFEST: &str = "([^"\\]*(?:\\.[^"\\]*)*)";',
                         generated)
    generation_source = PACKAGE_MANIFEST.read_text(encoding="utf-8")
    generation = re.search(r"CurrentApiVersion\s*=\s*(\d+)\s*;", generation_source)
    sdk_version_match = re.search(r"<Version>([^<]+)</Version>",
                                  SDK_PROJECT.read_text(encoding="utf-8"))
    if fingerprint is None or manifest is None:
        fail("cannot read the ABI fingerprint/manifest from abi_fingerprint.rs")
    if generation is None:
        fail("cannot read PackageManifest.CurrentApiVersion")
    if int(generation.group(1)) != 2:
        fail(f"contract generation is {generation.group(1)}, expected 2")
    if "ValidateRequiredSlots" not in tables or "Incomplete " not in tables:
        fail("generated GameTables.g.cs does not contain required-slot validation")
    header = manifest.group(1).split("\\n", 1)[0]
    counts = dict(re.findall(r"(record-count|table-count)=(\d+)", header))
    if not {"record-count", "table-count"} <= counts.keys():
        fail("ABI manifest does not declare record-count and table-count")
    return {
        "contract_generation": int(generation.group(1)),
        "fingerprint": fingerprint.group(1),
        "manifest": header.split(" ", 1)[0],
        "record_count": int(counts["record-count"]),
        "table_count": int(counts["table-count"]),
        "sdk_version": sdk_version_match.group(1).strip() if sdk_version_match else None,
    }


def run_abi_checks(env: dict[str, str]) -> dict[str, object]:
    """Check source/generated identity, then the generated table fingerprint."""
    run(["cargo", "build", "--locked", "--offline", "--jobs", "2",
         "-p", "slforge-modules", "--bin", "slforge-export"], env=env)
    binary = export_binary()
    if not binary.is_file():
        fail(f"slforge-export was not built at {binary}")
    run([str(binary), "--game-tables-check"], env=env)
    run([sys.executable, str(REPO / "tools" / "slforge-nextgen" /
                            "contract_identity_gate.py")], env=env)
    run([sys.executable, str(REPO / "tools" / "slforge-nextgen" /
                            "validate_contracts.py")], env=env)
    abi = parse_abi()
    abi["checks"] = {
        "game_tables_and_abi_records": "pass",
        "required_slots": "pass",
        "contract_identity_gate": "pass",
        "nextgen_contracts": "pass",
    }
    return abi


def generate_sdk(env: dict[str, str]) -> dict[str, Path]:
    if GENERATED_DIR.exists():
        shutil.rmtree(GENERATED_DIR)
    # The exporter itself invokes dotnet build for the generated Counter.
    # Its project and output arguments are absolute, so give the child CLI
    # the same global.json context as our direct managed commands.
    run([str(export_binary()), str(GENERATED_DIR), str(SDK_PROJECT)],
        env=env, cwd=DOTNET_WORKDIR)
    generated = {
        "counter_project": GENERATED_DIR / "SLForge.Counter" / "Generated.csproj",
        "counter_dll": GENERATED_DIR / "SLForge.Counter" / "bin" / "Release" / "net8.0" /
                       "SLForge.Counter.dll",
    }
    if not generated["counter_project"].is_file() or not generated["counter_dll"].is_file():
        fail("slforge-export did not produce the generated SLForge.Counter assembly")
    return generated


def _pack_roots(rid: str) -> tuple[list[Path], list[Path]]:
    filename = NETHOST_FILE[rid]
    dotnet_packs: list[Path] = []
    nuget: list[Path] = []
    for root in (os.environ.get("DOTNET_ROOT"), shutil.which("dotnet")):
        if not root:
            continue
        base = Path(root)
        base = base if base.is_dir() else base.parent
        candidates = (base, base / "dotnet", base.parent)
        for candidate in candidates:
            packs = candidate / "packs"
            if (packs / f"Microsoft.NETCore.App.Host.{rid}").is_dir():
                dotnet_packs.append(packs)
                break
    home = Path.home()
    nuget_root = Path(os.environ.get("NUGET_PACKAGES", home / ".nuget" / "packages"))
    for package in ("microsoft.netcore.app.host." + rid, "microsoft.netcore.app.runtime." + rid):
        path = nuget_root / package
        if path.is_dir():
            nuget.append(path)
    return dotnet_packs, nuget


def find_nethost(rid: str, major: int, explicit: Path | None) -> Path:
    filename = NETHOST_FILE[rid]
    if explicit is not None:
        candidate = explicit if explicit.is_file() else explicit / filename
        if candidate.is_file():
            return candidate
        fail(f"explicit nethost not found: {explicit}")
    override = os.environ.get("SLFORGE_NETHOST")
    if override:
        candidate = Path(override)
        candidate = candidate if candidate.is_file() else candidate / filename
        if candidate.is_file():
            return candidate
        fail(f"SLFORGE_NETHOST does not name {filename}: {override}")

    def rank(path: Path) -> tuple[int, tuple[int, ...]]:
        version = path.parents[3].name
        numbers = tuple(int(part) for part in re.findall(r"\d+", version)[:3])
        return (1 if numbers and numbers[0] == major else 0, numbers)

    candidates: list[Path] = []
    for packs in _pack_roots(rid)[0]:
        candidates.extend((packs / f"Microsoft.NETCore.App.Host.{rid}").glob(
            f"*/runtimes/{rid}/native/{filename}"))
    for package in _pack_roots(rid)[1]:
        candidates.extend(package.glob(f"*/runtimes/{rid}/native/{filename}"))
    matching = [candidate for candidate in candidates if rank(candidate)[0] == 1]
    if not matching:
        fail(
            f"{filename} for {rid} was not found for .NET {major} in the .NET "
            "host/runtime packs or NuGet cache. Install the matching .NET host pack, "
            "or set SLFORGE_NETHOST (or --nethost) explicitly."
        )
    return max(matching, key=rank)


def publish_host(staging: Path, rid: str, env: dict[str, str], *, clean: bool = False) -> None:
    args = ["dotnet", "publish", str(HOST_PROJECT), "-c", "Release", "-r", rid,
            "--self-contained", "false",
            "-o", str(staging / "host"), "--nologo",
            "-p:NuGetAudit=false", "-p:RestoreIgnoreFailedSources=true"]
    if clean:
        # Keep the actual build and every staged byte in the source-manifest digest.
        # Only the compiler's spelling of checkout-relative paths must be stable.
        # A terminating separator prevents mapping a sibling with the same prefix.
        root = str(REPO.resolve()) + os.sep
        if any(c in root for c in '%;,="\r\n') or "$(" in root or "@(" in root:
            fail("clean Host PathMap needs a checkout path without MSBuild/PathMap delimiters")
        if any(key.casefold() == "pathmap" and value for key, value in env.items()):
            fail("clean Host PathMap conflicts with an ambient PathMap; unset it for packaging")
        args.extend(("-p:Deterministic=true", f"-p:PathMap={root}=/_/src/"))
    run(args, env=env)


def build_portable_analyzer(staging: Path, sdk_dir: Path, clean_commit: str, env: dict[str, str]) -> dict:
    """Stage only the original portable analyzer DLL; retain its direct binary custody."""
    project = PORTABLE_ANALYZER_PROJECT
    with external_portable_work(REPO, staging, "portable-analyzer-") as work:
        snapshot = canonical_snapshot(REPO, work / "source", clean_commit)
        receipt_dir = work / "receipts"
        args = portable_arguments(snapshot, project, clean_commit, receipt_dir)
        run(["dotnet", "build", str(snapshot / project), "-c", "Release", "--nologo",
             "-p:NuGetAudit=false", "-p:RestoreIgnoreFailedSources=true", *args], env=portable_environment(env))
        portable = portable_receipt(REPO, snapshot, clean_commit, receipt_dir, project)
        parent = (snapshot / project).parent
        obj = parent / "obj" / "Release" / "netstandard2.0"
        built = parent / "bin" / "Release" / "netstandard2.0"
        portable["artifacts"] = {}
        for name in ("SLForge.Analyzers.dll", "SLForge.Analyzers.pdb"):
            source, direct = built / name, obj / name
            if not all(path.is_file() and not path.is_symlink() and path.stat().st_nlink == 1
                       for path in (source, direct)) or sha256(source) != sha256(direct):
                fail(f"portable analyzer obj/bin output mismatch: {name}")
            record = {"size": source.stat().st_size, "sha256": sha256(source)}
            record["staged"] = name.endswith(".dll")  # Existing kit omits analyzer PDB.
            portable["artifacts"][name] = record
        destination = sdk_dir / "analyzers" / "SLForge.Analyzers.dll"
        shutil.copy2(built / destination.name, destination)
        if sha256(destination) != portable["artifacts"][destination.name]["sha256"]:
            fail("portable analyzer staged DLL differs from compiler output")
        return portable


def _counter_project_bytes(sdk_reference: str) -> bytes:
    # Mirror the exact exporter template, accepting only its single expected
    # ProjectReference. Rebinding this path in a packaging-only copy changes
    # neither the public exporter nor the generated wrapper contract.
    escaped = (sdk_reference.replace("&", "&amp;").replace('"', "&quot;")
               .replace("<", "&lt;").replace(">", "&gt;"))
    return ('<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup>'
            '<TargetFramework>net8.0</TargetFramework><Nullable>enable</Nullable>'
            '<ImplicitUsings>enable</ImplicitUsings><AssemblyName>SLForge.Counter</AssemblyName>'
            '</PropertyGroup><ItemGroup><ProjectReference Include="' + escaped +
            '" /></ItemGroup></Project>').encode("utf-8")


def admit_counter_export(generated: dict[str, Path], snapshot: Path) -> dict[str, str]:
    """Admit only the exact current export into a fresh packaging-only graph."""
    project = generated["counter_project"]
    source = project.parent
    if (project != GENERATED_DIR / "SLForge.Counter" / "Generated.csproj"
            or source.resolve(strict=True) != source.absolute()):
        fail("unexpected generated Counter project location")
    source_names = {path.name for path in source.iterdir()}
    required_names = {"Generated.cs", "Generated.csproj", "contract.json"}
    if not required_names <= source_names <= required_names | {"obj", "bin"}:
        fail("unexpected generated Counter input roster")
    files = {}
    for name in ("Generated.cs", "Generated.csproj", "contract.json"):
        path = source / name
        if (not path.is_file() or path.is_symlink() or path.stat().st_nlink != 1
                or path.resolve(strict=True) != path.absolute()):
            fail(f"non-ordinary generated Counter input: {name}")
        data = path.read_bytes()
        if not data or data.startswith(b"\xef\xbb\xbf") or b"\r" in data or b"\x00" in data:
            fail(f"noncanonical generated Counter input: {name}")
        data.decode("utf-8", errors="strict")
        files[name] = data
    sdk_source = str(SDK_PROJECT.resolve(strict=True))
    if sdk_source.startswith("\\\\?\\"):
        sdk_source = sdk_source[4:]
    if files["Generated.csproj"] != _counter_project_bytes(sdk_source):
        fail("generated Counter project differs from the exact exporter template")
    contract = json.loads(files["contract.json"])
    if not isinstance(contract, dict) or contract.get("namespace") != "SLForge.Counter":
        fail("generated Counter contract namespace differs")
    target = (snapshot / COUNTER_PROJECT).parent
    sdk = snapshot / "slforge/SLForge.SDK/SLForge.SDK.csproj"
    rebound = "../../slforge/SLForge.SDK/SLForge.SDK.csproj"
    if not sdk.is_file() or (target / rebound).resolve() != sdk.resolve(strict=True):
        fail("portable Counter SDK reference is not canonical")
    target.mkdir(parents=True, exist_ok=False)
    files["Generated.csproj"] = _counter_project_bytes(rebound)
    for name, data in files.items():
        with (target / name).open("xb") as stream:
            stream.write(data)
    return {name: hashlib.sha256(data).hexdigest() for name, data in files.items()}


def build_portable_counter(staging: Path, sdk_dir: Path, generated: dict[str, Path], rid: str,
                           clean_commit: str, env: dict[str, str]) -> dict:
    # The exporter's previous ordinary build is a generation precondition only;
    # its obj/bin and project path are never reused by the packaged compiler.
    with external_portable_work(REPO, staging, "portable-counter-") as work:
        snapshot = canonical_snapshot(REPO, work / "source", clean_commit)
        project = snapshot / COUNTER_PROJECT
        inputs = admit_counter_export(generated, snapshot)
        if (project.parent / "obj").exists() or (project.parent / "bin").exists():
            fail("portable Counter project intermediates are not fresh")
        receipt_dir = work / "receipts"
        args = portable_arguments(snapshot, COUNTER_PROJECT, clean_commit, receipt_dir)
        counter_out = work / "publish"
        run(["dotnet", "publish", str(project), "-c", "Release", "-r", rid,
             "--self-contained", "false", "-o", str(counter_out), "--nologo",
             "-p:NuGetAudit=false", "-p:RestoreIgnoreFailedSources=true", *args],
            env=portable_environment(env))
        portable = portable_receipt(REPO, snapshot, clean_commit, receipt_dir, COUNTER_PROJECT)
        portable["export_inputs"] = inputs
        for name, expected in inputs.items():
            if sha256(project.parent / name) != expected:
                fail(f"generated Counter input drift during publish: {name}")
        expected_sources = {f"{project.parent.relative_to(snapshot).as_posix()}/Generated.cs"}
        expected_sources.update(row["path"] for row in portable["generated"])
        if {row["path"] for row in portable["compile"]} != expected_sources:
            fail("unexpected portable Counter compiler source roster")
        obj = project.parent / "obj" / "Release" / "net8.0" / rid
        built = project.parent / "bin" / "Release" / "net8.0" / rid
        portable["artifacts"] = {}
        for name in ("SLForge.Counter.dll", "SLForge.Counter.pdb"):
            paths = [base / name for base in (obj, built, counter_out)]
            if not all(path.is_file() and not path.is_symlink() and path.stat().st_nlink == 1
                       for path in paths) or len({sha256(path) for path in paths}) != 1:
                fail(f"portable Counter obj/bin/publish output mismatch: {name}")
            portable["artifacts"][name] = {"sha256": sha256(paths[0]), "size": paths[0].stat().st_size,
                                           "staged": name.endswith(".dll")}
        destination = sdk_dir / "SLForge.Counter.dll"
        shutil.copy2(counter_out / destination.name, destination)
        if sha256(destination) != portable["artifacts"][destination.name]["sha256"]:
            fail("portable Counter staged DLL differs from compiler output")
        return portable


def build_sdk_assets(staging: Path, generated: dict[str, Path], rid: str,
                     env: dict[str, str], clean_commit: str | None = None) -> dict | None:
    sdk_dir = staging / "sdk"
    sdk_dir.mkdir(parents=True)
    portable = None
    if clean_commit is not None:
        project = "slforge/SLForge.SDK/SLForge.SDK.csproj"
        with external_portable_work(REPO, staging, "portable-sdk-") as work:
            snapshot = canonical_snapshot(REPO, work / "source", clean_commit)
            receipt_dir = work / "receipts"
            args = portable_arguments(snapshot, project, clean_commit, receipt_dir)
            run(["dotnet", "build", str(snapshot / project), "-c", "Release", "--nologo",
                 "-p:GenerateDocumentationFile=true", "-p:NuGetAudit=false",
                 "-p:RestoreIgnoreFailedSources=true", *args], env=portable_environment(env))
            sdk_output = (snapshot / project).parent / "bin" / "Release" / "net8.0"
            portable = portable_receipt(REPO, snapshot, clean_commit, receipt_dir, project)
            shutil.copy2(sdk_output / "SLForge.SDK.dll", sdk_dir / "SLForge.SDK.dll")
            portable["text_output"] = canonical_text(sdk_output / "SLForge.SDK.xml", sdk_dir / "SLForge.SDK.xml")
    else:
        run(["dotnet", "build", str(SDK_PROJECT), "-c", "Release", "--nologo",
             "-p:GenerateDocumentationFile=true", "-p:NuGetAudit=false",
             "-p:RestoreIgnoreFailedSources=true"], env=env)
        sdk_output = SDK_PROJECT.parent / "bin" / "Release" / "net8.0"
        for name in ("SLForge.SDK.dll", "SLForge.SDK.xml"):
            source = sdk_output / name
            if not source.is_file():
                fail(f"missing SDK build output: {source}")
            shutil.copy2(source, sdk_dir / name)

    if clean_commit is not None:
        assert portable is not None
        portable["counter_inputs"] = build_portable_counter(staging, sdk_dir, generated, rid,
                                                           clean_commit, env)
    else:
        counter_out = staging / ".counter-publish"
        run(["dotnet", "publish", str(generated["counter_project"]), "-c", "Release",
             "-r", rid, "--self-contained", "false", "-o", str(counter_out), "--nologo",
             "-p:NuGetAudit=false", "-p:RestoreIgnoreFailedSources=true"], env=env)
        counter_dll = counter_out / "SLForge.Counter.dll"
        if not counter_dll.is_file():
            fail(f"missing generated Counter publish output: {counter_dll}")
        shutil.copy2(counter_dll, sdk_dir / "SLForge.Counter.dll")
        shutil.rmtree(counter_out)

    (sdk_dir / "analyzers").mkdir()
    if clean_commit is not None:
        assert portable is not None
        portable["analyzer_inputs"] = build_portable_analyzer(staging, sdk_dir, clean_commit, env)
    else:
        run(["dotnet", "build", str(ANALYZER_PROJECT), "-c", "Release", "--nologo",
             "-p:NuGetAudit=false", "-p:RestoreIgnoreFailedSources=true"], env=env)
        analyzer = ANALYZER_PROJECT.parent / "bin" / "Release" / "netstandard2.0" / \
            "SLForge.Analyzers.dll"
        if not analyzer.is_file():
            fail(f"missing analyzer output: {analyzer}")
        shutil.copy2(analyzer, sdk_dir / "analyzers" / "SLForge.Analyzers.dll")
    return portable


def check_staging(staging: Path, rid: str) -> None:
    forbidden_parts = {part.casefold() for part in FORBIDDEN_PARTS}
    forbidden_names = {name.casefold() for name in FORBIDDEN_NAMES}
    for path in staging.rglob("*"):
        rel = path.relative_to(staging)
        if any(part.casefold() in forbidden_parts for part in rel.parts):
            fail(f"refusing forbidden path in staging: {rel.as_posix()}")
        if path.is_file() and path.name.casefold() in forbidden_names:
            fail(f"refusing forbidden file in staging: {rel.as_posix()}")
    for relative in REQUIRED_HOST_FILES:
        if not (staging / "host" / relative).is_file():
            fail(f"host publish is missing {relative}")
    if not (staging / "nethost" / NETHOST_FILE[rid]).is_file():
        fail("nethost binary is missing from staging")
    for required in ("sdk/SLForge.SDK.dll", "sdk/SLForge.SDK.xml",
                     "sdk/SLForge.Counter.dll", "sdk/analyzers/SLForge.Analyzers.dll"):
        if not (staging / required).is_file():
            fail(f"SDK staging is missing {required}")


def write_manifest(staging: Path, rid: str, version: str, commit: str,
                   abi: dict[str, object], runtime: dict, dotnet_sdk: str,
                   portable: dict | None = None) -> None:
    files = []
    for path in sorted(staging.rglob("*"), key=lambda item: item.relative_to(staging).as_posix()):
        if path.is_file():
            files.append({
                "path": path.relative_to(staging).as_posix(),
                "size": path.stat().st_size,
                "sha256": sha256(path),
            })
    manifest = {
        "schema": "slforge-runtime-manifest-1",
        "product_version": version,
        "git_commit": commit,
        "target": rid,
        "abi": abi,
        "host_entry": "host/" + HOST_ENTRY,
        "nethost": {rid: "nethost/" + NETHOST_FILE[rid]},
        "runtime": runtime,
        "dotnet_sdk": dotnet_sdk,
        "files": files,
    }
    if portable is not None:
        manifest["portable_sdk_inputs"] = portable
    (staging / "manifest.json").write_text(
        json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def build(rid: str, out: Path, env: dict[str, str], commit: str, version: str,
          framework: str, nethost_explicit: Path | None, *, dirty: bool = False) -> None:
    major = int(framework.split(".", 1)[0].lstrip("net"))
    dotnet_sdk = managed_sdk_version(env, major)
    if out.exists() and not out.is_dir():
        fail(f"--out exists and is not a directory: {out}")
    staging = out.with_name(out.name + ".staging")
    if staging.exists():
        shutil.rmtree(staging)
    out.parent.mkdir(parents=True, exist_ok=True)
    staging.mkdir(parents=True)
    try:
        abi = run_abi_checks(env)
        say(f"ABI check passed: generation {abi['contract_generation']}, "
            f"fingerprint {abi['fingerprint']} ({abi['record_count']} records/" 
            f"{abi['table_count']} tables)")

        generated = generate_sdk(env)
        say("generated SLForge.Counter assembly")

        publish_host(staging, rid, env, clean=not dirty)
        runtime = read_component_runtime(staging / "host")
        say("published host (framework-dependent; requires installed .NET 8 runtime)")

        nethost = find_nethost(rid, major, nethost_explicit)
        (staging / "nethost").mkdir()
        shutil.copy2(nethost, staging / "nethost" / NETHOST_FILE[rid])
        say(f"copied nethost from {nethost}")

        portable = build_sdk_assets(staging, generated, rid, env, None if dirty else commit)
        check_staging(staging, rid)
        write_manifest(staging, rid, version, commit, abi, runtime, dotnet_sdk, portable)
        if out.exists():
            shutil.rmtree(out)
        staging.rename(out)
        say(f"staged {rid} runtime at {out}")
        say(f"manifest: {out / 'manifest.json'}")
    except BaseException:
        shutil.rmtree(staging, ignore_errors=True)
        raise


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Stage the SLForge managed runtime for the unified build.")
    parser.add_argument("--rid", required=True, choices=RIDS,
                        help="target runtime identifier")
    parser.add_argument("--out", required=True, type=Path,
                        help="staging directory, e.g. artifacts/build/win-x64/slforge")
    parser.add_argument("--allow-dirty", action="store_true",
                        help="allow a dirty worktree; recorded builds should use a clean commit")
    parser.add_argument("--self-contained", dest="self_contained",
                        choices=("auto", "true", "false"), default="false",
                        help="native component supports framework-dependent only; auto is a compatibility alias for false")
    parser.add_argument("--nethost", type=Path,
                        help="explicit nethost.dll/libnethost.so (or its directory)")
    parser.add_argument("--force-framework-dependent", action="store_true",
                        help=argparse.SUPPRESS)
    args = parser.parse_args(argv)

    out = args.out.resolve()
    anchor = Path(out.anchor)
    if out == anchor or out == REPO or out in REPO.parents:
        print(f"refusing unsafe --out: {out}", file=sys.stderr)
        return 2
    if args.self_contained == "true":
        parser.error("self-contained app publishing is unsupported by the native nethost/hostfxr component API")

    env = build_env()
    try:
        version = read_version()
        commit, dirty = git_state()
        if dirty and not args.allow_dirty:
            fail("working tree is not clean; commit changes or pass --allow-dirty for a local probe")
        if dirty:
            say("WARNING: dirty worktree; resulting commit SHA does not describe the sources")
        framework = target_framework()
        build(args.rid, out, env, commit, version, framework, args.nethost, dirty=dirty)
        say(f"done: target={args.rid} commit={commit[:12]} self_contained=False")
        return 0
    except (BuildError, PortableBuildError) as error:
        print(f"[slforge-build] ERROR: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
