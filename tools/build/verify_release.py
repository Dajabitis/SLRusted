#!/usr/bin/env python3
"""Verify all release kits in dist/ and write the combined release manifest.

Checks every present kit (Windows/Linux server, SDK, Developer Tools):
archive name and sidecar digest, revision and version, the archive allowlist,
the embedded SLForge payload manifest, internal checksums and the data/private
denylist.  Writes dist/SHA256SUMS.txt and dist/release-manifest.json.

This does not runtime-test the kits; use tools/release/verify.py smoke and the
clean-install acceptance for that.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import tarfile
import tempfile
import zipfile
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[2]
DIST = ROOT / "dist"

DENIED_PARTS = {"data", "appdata", "benchmarks", "bench", "lab", "experiments",
                "fixtures", "obj", "bin"}
DENIED_NAMES = {"slrusted.toml", "central_token_key.json", "schema.json",
                "items.json", "identities.json", "colliders.json", "mapgen.json",
                "roles.json", "hitbox_poses.json"}
PRIVATE_SUFFIXES = {".pem", ".key", ".pfx", ".p12", ".snk", ".jks", ".keystore"}


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def fail(message: str) -> None:
    raise SystemExit(message)


def load_json(path: Path) -> dict:
    try:
        return json.loads(path.read_text(encoding="utf-8-sig"))
    except FileNotFoundError:
        fail(f"missing file: {path}")
    except json.JSONDecodeError as error:
        fail(f"invalid JSON in {path}: {error}")


def unpack(archive: Path, destination: Path, root: str) -> Path:
    def check(names: list[str]) -> None:
        if len({name.casefold() for name in names}) != len(names):
            fail(f"duplicate archive paths in {archive.name}")
        for name in names:
            parts = PurePosixPath(name).parts
            if (len(parts) < 2 or parts[0] != root or name != "/".join(parts)
                    or any(part in (".", "..") for part in parts)):
                fail(f"unsafe archive member in {archive.name}: {name}")

    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as source:
            check(source.namelist())
            if any(info.is_dir() or info.external_attr >> 28 != 8
                   for info in source.infolist()):
                fail(f"{archive.name} contains a non-regular file")
            source.extractall(destination)
    else:
        with tarfile.open(archive, "r:gz") as source:
            members = source.getmembers()
            check([member.name for member in members])
            if any(not member.isfile() or member.mode not in (0o644, 0o755)
                   for member in members):
                fail(f"{archive.name} contains a non-regular file or unsupported mode")
            source.extractall(destination, filter="data")
    return destination / root


def assert_safe(stage: Path, allow_rust_source_bins: bool = False) -> None:
    for path in stage.rglob("*"):
        relative = path.relative_to(stage)
        for part in relative.parts:
            if part.casefold() not in DENIED_PARTS:
                continue
            # The exported Rust SDK carries the canonical slforge-export source,
            # which lives under src/bin. That is source, not a build output.
            if (allow_rust_source_bins and part.casefold() in ("bin", "obj")
                    and relative.parts[0].casefold() == "rust-sdk"):
                continue
            fail(f"denied path in kit: {relative.as_posix()}")
        if path.name.casefold() in DENIED_NAMES:
            fail(f"private/forbidden file in kit: {relative.as_posix()}")
        if path.suffix.casefold() in PRIVATE_SUFFIXES:
            fail(f"private key material in kit: {relative.as_posix()}")
        if path.is_symlink():
            fail(f"symbolic link in kit: {relative.as_posix()}")


def check_archive(archive: Path, sidecar_path: Path) -> dict:
    if not archive.is_file():
        fail(f"missing kit: {archive.name}")
    sidecar = load_json(sidecar_path)
    # Server sidecars nest archive metadata; SLForge toolkits describe it at top level.
    info = sidecar.get("archive") if isinstance(sidecar.get("archive"), dict) else sidecar
    if info.get("name") != archive.name:
        fail(f"sidecar name differs: {archive.name}")
    if info.get("sha256") != sha256(archive):
        fail(f"sidecar digest differs: {archive.name}")
    if info.get("size") is not None and info["size"] != archive.stat().st_size:
        fail(f"sidecar size differs: {archive.name}")
    return sidecar


def check_checksums(archive_path: Path) -> None:
    sums_path = archive_path.parent / "SHA256SUMS.txt"
    if not sums_path.is_file():
        root = archive_path.parent
        candidates = list(root.glob("SHA256SUMS.txt"))
        if not candidates:
            fail(f"no SHA256SUMS.txt inside {archive_path.name}")
    stage = archive_path.parent
    sums = sums_path.read_text(encoding="utf-8").splitlines()
    for line in sums:
        if not line.strip():
            continue
        digest, _, relative = line.partition("  ")
        target = stage / relative
        if not target.is_file() or sha256(target) != digest:
            fail(f"internal checksum mismatch in {archive_path.name}: {relative}")


def verify_server(archive: Path, sidecar: dict, version: str, commit: str,
                  destination: Path) -> dict:
    name = archive.name
    if name.startswith("SLRusted-v"):
        os_name = "windows" if name.endswith("windows-x86_64.zip") else "linux"
        if os_name == "linux" and not name.endswith("linux-x86_64.tar.gz"):
            fail(f"unexpected server archive name: {name}")
    else:
        fail(f"unexpected server archive name: {name}")
    root = f"SLRusted-v{version}-{os_name}-x86_64"
    if name not in (root + ".zip", root + ".tar.gz"):
        fail(f"server archive name does not match version: {name}")
    stage = unpack(archive, destination, root)
    assert_safe(stage)

    expected = {"slrusted.exe" if os_name == "windows" else "slrusted",
                "start-server.cmd" if os_name == "windows" else "start-server.sh",
                "slrusted.example.toml", "CHANGELOG.md", "INSTALLATION.md",
                "LICENSE-NOTICE.txt", "REQUIRED-LOCAL-FILES.txt",
                "THIRD-PARTY-NOTICES", "release-manifest.json", "slforge"}
    if os_name == "linux":
        expected.add("slrusted.service")
    if {path.name for path in stage.iterdir()} != expected:
        fail(f"unexpected server kit file list: {sorted(path.name for path in stage.iterdir())}")

    inner = load_json(stage / "release-manifest.json")
    if inner != {key: value for key, value in sidecar.items() if key != "archive"}:
        fail("inner and outer server manifests differ")
    if inner.get("git_commit") != commit or inner.get("version") != version:
        fail("server kit revision or version differs from the release")
    if inner.get("product_version") != version:
        fail("server kit product version differs from VERSION")
    binary = "slrusted.exe" if os_name == "windows" else "slrusted"
    binary_hash = sha256(stage / binary)
    if inner["binary"]["sha256"] != binary_hash:
        fail("server binary digest differs from the manifest")
    slforge = inner.get("slforge", {})
    if not slforge.get("included"):
        fail("server kit does not embed the SLForge runtime")
    if slforge.get("git_commit") != commit or slforge.get("product_version") != version:
        fail("embedded SLForge runtime revision/version differs from the server")
    if not isinstance(slforge.get("abi"), dict):
        fail("server kit does not record the SLForge ABI contract")
    payload_manifest = stage / "slforge" / "payload-manifest.json"
    if sha256(payload_manifest) != slforge.get("payload_manifest_sha256"):
        fail("embedded SLForge payload manifest digest differs")
    payload = load_json(payload_manifest)
    if payload.get("git_commit") != commit or payload.get("product_version") != version:
        fail("embedded SLForge payload revision/version differs from the manifest")
    if payload.get("abi") != slforge.get("abi"):
        fail("embedded SLForge ABI differs from the server manifest")
    slforge_dir = stage / "slforge"
    expected_payload = {"host", "payload-manifest.json", "plugins", "nethost.dll" if os_name == "windows" else "libnethost.so"}
    if {entry.name for entry in slforge_dir.iterdir()} != expected_payload:
        fail("unexpected slforge payload layout")
    if not (slforge_dir / "host" / "SLForge.Host.Game.dll").is_file():
        fail("SLForge host assembly is missing from the server kit")
    if not (slforge_dir / "host" / "SLForge.Host.Game.runtimeconfig.json").is_file():
        fail("SLForge host runtimeconfig is missing from the server kit")
    if not (slforge_dir / "host" / "SLForge.SDK.dll").is_file():
        fail("SLForge SDK assembly is missing from the server kit host payload")
    if not (slforge_dir / "plugins" / "README.md").is_file():
        fail("SLForge plugin directory marker is missing")

    example = (stage / "slrusted.example.toml").read_text(encoding="utf-8")
    for needle in ("enabled = true", 'host = "slforge/host/SLForge.Host.Game.dll"',
                   f'nethost = "slforge/{"nethost.dll" if os_name == "windows" else "libnethost.so"}"',
                   'plugins = "slforge/plugins"'):
        if needle not in example:
            fail(f"example configuration does not enable the embedded runtime: missing {needle}")
    archive_info = sidecar["archive"]
    return {"kind": "server", "target": inner["target"], "name": name,
            "sha256": archive_info["sha256"], "size": archive_info["size"],
            "version": version, "git_commit": commit}


def verify_sdk_kit(archive: Path, sidecar: dict, version: str, commit: str,
                   kind: str, destination: Path) -> dict:
    if kind == "sdk":
        root = f"SLForge-SDK-v{version}"
        expect_kit = "sdk"
        manifest_name = "sdk-manifest.json"
        required = ["csharp/SLForge.SDK.dll", "csharp/SLForge.SDK.xml",
                    "csharp/SLForge.Counter.dll"]
    else:
        root = f"SLForge-DeveloperTools-v{version}"
        expect_kit = "devtools"
        manifest_name = "devtools-manifest.json"
        required = ["manifest-tool/SLForge.ManifestTool.dll",
                    "tools/slforge-cli/slforge.py",
                    "templates/plugins"]
    if archive.name != root + ".zip":
        fail(f"unexpected {expect_kit} archive name: {archive.name}")
    stage = unpack(archive, destination, root)
    assert_safe(stage, allow_rust_source_bins=True)
    if sidecar.get("kit") != expect_kit:
        fail(f"{archive.name} sidecar kit differs")
    if sidecar.get("version") != version or sidecar.get("product_version") != version:
        fail(f"{archive.name} version differs from VERSION")
    if sidecar.get("git_commit") != commit:
        fail(f"{archive.name} revision differs from the release")
    if sidecar.get("sdk_contract_version") != "2.0.0" or sidecar.get("sdk_api_version") != 2:
        fail(f"{archive.name} SDK contract version differs from 2.0.0/2")
    manifest = load_json(stage / manifest_name)
    if manifest.get("kit") != expect_kit or manifest.get("version") != version:
        fail(f"{archive.name} inner manifest kit/version differs")
    if manifest.get("productVersion") != version or manifest.get("gitCommit") != commit:
        fail(f"{archive.name} inner manifest revision differs")
    if manifest.get("gitDirty") is not False:
        fail(f"{archive.name} was built from a dirty tree")
    if manifest.get("sdkContractVersion") != "2.0.0" or manifest.get("sdkApiVersion") != 2:
        fail(f"{archive.name} inner SDK contract version differs")
    for relative in required:
        if not (stage / relative).exists():
            fail(f"{archive.name} is missing {relative}")
    listed = set()
    for entry in manifest.get("files", []):
        target = stage / entry["path"]
        if not target.is_file():
            fail(f"{archive.name} manifest lists a missing file: {entry['path']}")
        if sha256(target) != entry["sha256"] or target.stat().st_size != entry["size"]:
            fail(f"{archive.name} file digest differs: {entry['path']}")
        listed.add(entry["path"])
    extra = {path.relative_to(stage).as_posix() for path in stage.rglob("*") if path.is_file()}
    extra -= {manifest_name, "SHA256SUMS.txt"}
    if listed != extra:
        fail(f"{archive.name} manifest does not cover exactly the archive files")
    sums = (stage / "SHA256SUMS.txt").read_text(encoding="utf-8").splitlines()
    summed = set()
    for line in sums:
        if not line.strip():
            continue
        digest, _, relative = line.partition("  ")
        if sha256(stage / relative) != digest:
            fail(f"{archive.name} SHA256SUMS mismatch: {relative}")
        summed.add(relative)
    # SHA256SUMS covers every file in the kit, including the manifest itself.
    if summed != listed | {manifest_name}:
        fail(f"{archive.name} SHA256SUMS does not cover exactly the archived files")
    return {"kind": expect_kit, "target": sidecar.get("target"), "name": archive.name,
            "sha256": sidecar["sha256"], "size": sidecar["size"],
            "version": version, "git_commit": commit}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dist", type=Path, default=DIST)
    parser.add_argument("--version", required=True)
    parser.add_argument("--commit", required=True)
    args = parser.parse_args()
    dist = args.dist.resolve()
    version = args.version

    kits = []
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        for os_name, suffix in (("windows", ".zip"), ("linux", ".tar.gz")):
            archive = dist / f"SLRusted-v{version}-{os_name}-x86_64{suffix}"
            sidecar_path = dist / f"SLRusted-v{version}-{os_name}-x86_64.json"
            if archive.is_file():
                sidecar = check_archive(archive, sidecar_path)
                kits.append(verify_server(archive, sidecar, version, args.commit,
                                          base / f"server-{os_name}"))
            elif sidecar_path.is_file():
                fail(f"sidecar exists without its archive: {sidecar_path.name}")
        for kind, label in (("sdk", "SLForge-SDK"), ("devtools", "SLForge-DeveloperTools")):
            archive = dist / f"{label}-v{version}.zip"
            sidecar_path = dist / f"{label}-v{version}.json"
            if archive.is_file():
                sidecar = check_archive(archive, sidecar_path)
                kits.append(verify_sdk_kit(archive, sidecar, version, args.commit,
                                           kind, base / kind))
            elif sidecar_path.is_file():
                fail(f"sidecar exists without its archive: {sidecar_path.name}")

    if not kits:
        fail("no release kits found in dist/")
    names = [kit["name"] for kit in kits]
    with (dist / "SHA256SUMS.txt").open("w", encoding="utf-8", newline="\n") as handle:
        for kit in sorted(kits, key=lambda item: item["name"]):
            handle.write(f"{kit['sha256']}  {kit['name']}\n")
    combined = {"version": version, "git_commit": args.commit, "kits": kits}
    (dist / "release-manifest.json").write_text(
        json.dumps(combined, indent=2, sort_keys=True) + "\n", encoding="utf-8", newline="\n")
    print(f"verified {len(kits)} kit(s) for {version} at {args.commit}")
    for kit in kits:
        print(f"  {kit['kind']:8} {kit['name']}  {kit['sha256']}")


if __name__ == "__main__":
    main()
