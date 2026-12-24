#!/usr/bin/env python3
"""One-command build and packaging pipeline for SLRusted and SLForge.

The pipeline builds every deliverable from one Git revision on the native
platform and writes the four release kits into dist/:

    SLRusted-v<version>-windows-x86_64.zip   (on Windows)
    SLRusted-v<version>-linux-x86_64.tar.gz  (on Linux)
    SLForge-SDK-v<version>.zip
    SLForge-DeveloperTools-v<version>.zip

Use build.ps1 (Windows) or build.sh (Linux) from the repository root.  The
pipeline refuses a dirty worktree and never publishes or uploads anything.
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import shutil
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(Path(__file__).resolve().parent))
from managed_sdk import ManagedSdkError, probe_version, validate_version
DIST = ROOT / "dist"
BUILD = ROOT / "artifacts" / "build"
VERSION_FILE = ROOT / "VERSION"
SLFORGE_BUILD = ROOT / "tools" / "build" / "slforge_build.py"
SDK_PACKAGE = ROOT / "tools" / "build" / "package_slforge.py"
SERVER_PACKAGE = ROOT / "tools" / "release" / "package.py"
VERIFY = ROOT / "tools" / "release" / "verify.py"
RELEASE_VERIFY = ROOT / "tools" / "build" / "verify_release.py"
PYTHON = sys.executable


def current_rid() -> str:
    system = platform.system()
    if system == "Windows":
        return "win-x64"
    if system == "Linux":
        return "linux-x64"
    raise SystemExit(f"unsupported build platform: {system}")


def run(command: list[str], env: dict[str, str] | None = None) -> None:
    print(f"\n==> {' '.join(command)}", flush=True)
    subprocess.run(command, cwd=ROOT, env=env, check=True)


def output(command: list[str]) -> str:
    return subprocess.check_output(command, cwd=ROOT, text=True).strip()


def e2e_data(args: argparse.Namespace) -> Path:
    source = args.e2e_data or args.smoke_data
    if source is None:
        value = os.environ.get("SLRUSTED_TEST_DATA") or os.environ.get(
            "SLRUSTED_PB2_SESSION_DATA_ROOT")
        if not value:
            raise SystemExit("--e2e needs world data: pass --e2e-data, --smoke-data, "
                             "or set SLRUSTED_TEST_DATA")
        source = Path(value)
    source = source.resolve(strict=True)
    if not source.is_dir():
        raise SystemExit(f"world data root is not a directory: {source}")
    return source


def preflight(version: str) -> None:
    if not VERSION_FILE.is_file():
        raise SystemExit("VERSION is missing")
    if not version:
        raise SystemExit("VERSION is empty")
    dirty = output(["git", "status", "--porcelain", "--untracked-files=all"])
    if dirty:
        raise SystemExit("refusing to build from a dirty worktree:\n" + dirty)
    for path in (SLFORGE_BUILD, SERVER_PACKAGE, VERIFY):
        if not path.is_file():
            raise SystemExit(f"missing build tool: {path.relative_to(ROOT)}")
    if not (ROOT / "Cargo.lock").is_file():
        raise SystemExit("Cargo.lock is missing; the build is not lock-pinned")
    for tool in ("cargo", "rustc", "dotnet", "git"):
        if shutil.which(tool) is None:
            raise SystemExit(f"required tool is not on PATH: {tool}")
    print(f"SLRusted unified build {version}")
    print(f"  revision: {output(['git', 'rev-parse', 'HEAD'])}")
    print(f"  platform: {current_rid()}")
    print(f"  python:   {PYTHON}")
    try:
        sdk = probe_version("dotnet", ROOT / "slforge")
    except ManagedSdkError as error:
        raise SystemExit(str(error)) from error
    print(f"  dotnet:   {sdk} (pinned managed SDK)")
    print(f"  rustc:    {output(['rustc', '--version'])}")


def build_slforge(rid: str) -> Path:
    payload = BUILD / rid / "slforge"
    run([PYTHON, "-I", str(SLFORGE_BUILD), "--rid", rid, "--out", str(payload)])
    manifest = payload / "manifest.json"
    if not manifest.is_file():
        raise SystemExit("SLForge build did not produce manifest.json")
    metadata = json.loads(manifest.read_text(encoding="utf-8"))
    if metadata.get("git_commit") != output(["git", "rev-parse", "HEAD"]):
        raise SystemExit("SLForge payload was not built from the current revision")
    if not isinstance(metadata.get("abi"), dict):
        raise SystemExit("SLForge payload lacks ABI metadata")
    try:
        validate_version(ROOT / "slforge", str(metadata.get("dotnet_sdk", "")))
    except ManagedSdkError as error:
        raise SystemExit(str(error)) from error
    print(f"SLForge payload ready: {payload}")
    return payload


def run_tests(env: dict[str, str], offline: bool) -> None:
    command = ["cargo", "test", "--locked", "--workspace", "--jobs", "2"]
    if offline:
        command.append("--offline")
    run(command, env=env)
    run([PYTHON, "-I", "-m", "unittest", "discover", "-s", "tools/release/tests"],
        env=env)


def package_server(rid: str, payload: Path, env: dict[str, str], offline: bool,
                   private_archive: Path | None = None, private_receipt: Path | None = None) -> None:
    command = [
        PYTHON, "-I", str(SERVER_PACKAGE),
        "--slforge-payload", str(payload),
        "--out", str(DIST),
    ]
    if offline:
        command.append("--offline")
    if private_archive is not None and private_receipt is not None:
        command.extend(["--private-runtime-archive", str(private_archive),
                        "--private-runtime-receipt", str(private_receipt)])
    # The core binary must keep the accepted parallel-physics feature.
    command.extend(["--features", "rapier-parallel"])
    run(command, env=env)


def unpack_server(rid: str, version: str, data: Path) -> Path:
    """Unpack the fresh server kit and turn it into a clean E2E install.

    The kit ships slrusted.example.toml (no slrusted.toml, no AppData and no
    world data), so the E2E install copies the example to slrusted.toml, points
    its world data at the caller's data root and creates the empty AppData.
    """
    windows = platform.system() == "Windows"
    os_name = "windows" if windows else "linux"
    archive = DIST / (f"SLRusted-v{version}-{os_name}-x86_64"
                      + (".zip" if windows else ".tar.gz"))
    if not archive.is_file():
        raise SystemExit("--e2e needs the server kit; run without --skip-server")
    install = BUILD / rid / "install"
    if install.exists():
        shutil.rmtree(install)
    install.mkdir(parents=True)
    if windows:
        with zipfile.ZipFile(archive) as bundle:
            bundle.extractall(install)
    else:
        with tarfile.open(archive, "r:gz") as bundle:
            bundle.extractall(install, filter="data")
    roots = [entry for entry in install.iterdir() if entry.is_dir()]
    if len(roots) != 1:
        raise SystemExit("server kit does not contain exactly one root directory")
    root = roots[0]
    example = (root / "slrusted.example.toml").read_text(encoding="utf-8")
    config = example.replace('data = "data"', f'data = "{data.as_posix()}"')
    if config == example:
        raise SystemExit("example configuration has no world data line to redirect")
    (root / "slrusted.toml").write_text(config, encoding="utf-8", newline="\n")
    (root / "AppData").mkdir()
    return root


def package_sdk(rid: str, payload: Path, env: dict[str, str], e2e: bool,
                install: Path | None = None) -> None:
    if not SDK_PACKAGE.is_file():
        raise SystemExit("SDK packager is missing: tools/build/package_slforge.py")
    command = [
        PYTHON, "-I", str(SDK_PACKAGE),
        "--rid", rid,
        "--slforge-build", str(payload),
        "--out", str(DIST),
    ]
    if e2e:
        command.append("--e2e")
    if install is not None:
        command.extend(["--server-install", str(install)])
    run(command, env=env)


def verify_release(version: str) -> None:
    commit = output(["git", "rev-parse", "HEAD"])
    run([PYTHON, "-I", str(RELEASE_VERIFY), "--dist", str(DIST),
         "--version", version, "--commit", commit])


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tests", action="store_true",
                        help="run workspace tests and packaging self-tests (needs PB2 data for full coverage)")
    parser.add_argument("--skip-tests", action="store_true", help=argparse.SUPPRESS)
    parser.add_argument("--strict-fixtures", action="store_true",
                        help="run the strict release fixture preflight (needs PB2 data)")
    parser.add_argument("--smoke-data", type=Path,
                        help="PB2 data root; run the installed server smoke test on the fresh kit")
    parser.add_argument("--skip-server", action="store_true")
    parser.add_argument("--skip-sdk", action="store_true")
    parser.add_argument("--smoke-profile", type=Path, help="explicit expected facility and data receipt profile")
    parser.add_argument("--skip-verify", action="store_true")
    parser.add_argument("--e2e", action="store_true",
                        help="run plugin create/build/install/run against the packaged SDK")
    parser.add_argument("--e2e-data", type=Path,
                        help="world data root for the plugin E2E (falls back to --smoke-data or SLRUSTED_TEST_DATA)")
    parser.add_argument("--private-runtime-archive", type=Path, help="opt-in verified official .NET runtime archive")
    parser.add_argument("--private-runtime-receipt", type=Path, help="publisher SHA-512 receipt JSON")
    parser.add_argument("--no-offline", action="store_true",
                        help="allow Cargo to access the network (not reproducible)")
    args = parser.parse_args()
    if bool(args.private_runtime_archive) != bool(args.private_runtime_receipt):
        parser.error("--private-runtime-archive and --private-runtime-receipt must be supplied together")
    if args.private_runtime_archive:
        if args.skip_server:
            parser.error("private runtime packaging requires the server kit")
        # Fail before any expensive build on missing/wrong publisher archive inputs.
        sys.path.insert(0, str(SERVER_PACKAGE.parent))
        from private_runtime import require_framework, validate_archive_input
        private_input = validate_archive_input(args.private_runtime_archive, args.private_runtime_receipt, current_rid())
        require_framework(private_input.identity, "8.0.0")
        args.private_runtime_archive = args.private_runtime_archive.resolve(strict=True)
        args.private_runtime_receipt = args.private_runtime_receipt.resolve(strict=True)
    if bool(args.smoke_data) != bool(args.smoke_profile):
        parser.error("--smoke-data and --smoke-profile must be supplied together")
    if args.smoke_profile:
        args.smoke_profile = args.smoke_profile.resolve(strict=True)
        args.smoke_data = args.smoke_data.resolve(strict=True)
        # Fail before any expensive build if the private smoke inputs disagree.
        sys.path.insert(0, str(VERIFY.parent))
        from smoke_profile import load_profile
        load_profile(args.smoke_profile, args.smoke_data)

    version = VERSION_FILE.read_text(encoding="utf-8").strip()
    preflight(version)
    rid = current_rid()
    env = os.environ.copy()
    env.setdefault("SLRUSTED_PYTHON", PYTHON)
    if args.strict_fixtures:
        env["SLRUSTED_RELEASE_FIXTURE_PREFLIGHT"] = "strict"
        env["SLRUSTED_STRICT_FIXTURES"] = "1"
        for variable in ("SL_MANAGED", "SLRUSTED_TEST_DATA"):
            if not env.get(variable):
                raise SystemExit(f"--strict-fixtures requires {variable}")
    else:
        env.setdefault("SLRUSTED_RELEASE_FIXTURE_PREFLIGHT", "hosted-data-free")

    if args.tests:
        run_tests(env, offline=not args.no_offline)

    payload = build_slforge(rid)

    if not args.skip_server:
        package_server(rid, payload, env, offline=not args.no_offline,
                       private_archive=args.private_runtime_archive, private_receipt=args.private_runtime_receipt)
    if not args.skip_sdk:
        install = None
        if args.e2e:
            if args.skip_server:
                raise SystemExit("--e2e requires the server kit; do not pass --skip-server")
            data = e2e_data(args)
            install = unpack_server(rid, version, data)
            print(f"server kit unpacked for plugin E2E: {install}")
        package_sdk(rid, payload, env, e2e=args.e2e, install=install)

    if args.smoke_data:
        data = args.smoke_data.resolve(strict=True)
        windows = platform.system() == "Windows"
        suffix = ".zip" if windows else ".tar.gz"
        os_name = "windows" if windows else "linux"
        archive = DIST / f"SLRusted-v{version}-{os_name}-x86_64{suffix}"
        sidecar = DIST / f"SLRusted-v{version}-{os_name}-x86_64.json"
        run([PYTHON, "-I", str(VERIFY), "smoke", str(archive), str(sidecar),
             "--data", str(data), "--profile", str(args.smoke_profile)], env=env)

    if not args.skip_verify:
        verify_release(version)

    print("\nUnified build finished.")
    print(f"Kits: {DIST}")


if __name__ == "__main__":
    main()
