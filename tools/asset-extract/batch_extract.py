"""Run qualified ordinary asset extractors with conservative, content-addressed receipts."""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
import hashlib
import importlib.metadata as metadata
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
from collections import defaultdict

POLICY = 3
STAGE_TIMEOUT_SECONDS = 180
INVENTORY_PIN = "806784f116f23433e70e079418ac9c6216af2b4dbf5f7b1cf153b91d052ebd2e"
VERSION_PIN = "455cd12d4d53b10cf619a8ec1b5c3de724248ebfcc2a2658cce619ca4adea340"
QUALIFIED_METADATA_SHA256 = frozenset({
    "e49ba988ffaa392d473b5e7b02056edc9c1f5f8a632867b84ce1dd3fe461f580",  # original nine enums
    "2f3b0cfd1db8c1d371ec5edf4dec6d497d74bf34c9f984d96999b1198a863ecb",  # plus CandyKindID
    "466b070b9f08e75a7ac6f9e49df857b09a6151ffd70fb1c141814f15a74d6e23",  # plus ItemFlags and PrimitiveType
})
VERSION = "15.0.0-public-beta-2-78f82a89"
BUILD = 27538155
GIB = 1024 ** 3


@dataclass(frozen=True)
class Stage:
    mode: str
    output: str
    collection: str | None
    count: int
    keys: tuple[str, ...]
    required: tuple[str, ...]
    approved_sha256: str | None = None


STAGES = {
    stage.mode: stage for stage in (
        Stage("items", "items.json", "items", 70, ("item_type",), ("script", "prefab", "category", "fields"), "9f10fa091c5b152bd5b765977602d8afe64509bbe3b38fc62c1c7e97e89279e8"),
        Stage("roles", "roles.json", None, 45, ("role", "script", "object"), ("team", "movement", "spawnpoint_handler"), "99c56d6cecf7a888056937663ba627be7a42fbdc40ef0fb7159166ff64ffeb3c"),
        Stage("lockers", "locker_anim.json", "prefabs", 25, ("object",), ("chambers",), "41ca8dc2af7a1c412e0ceedf61222b4f99052d9ed1628d0a9ecd9e32fb4ddf67"),
        Stage("chopper", "chopper.json", "clips", 3, ("name",), ("value",), "3c45ac1a9fb80cf073d20097b765bc9c121d56451e5f1169f81cb17febb3d987"),
        Stage("cassie", "cassie.json", "lines", 974, ("api_name", "type"), ("duration",), "4494a32126b11e51c3a4ffefebd177a20dc43a4ab486feb443d14b94f6b0ffb1"),
        Stage("disguises", "disguises.json", "disguises", 16, ("name", "target_role"), ("script", "essence_cost"), "a41c1090c3855d0aa4499628a9ecc2ae96e1ba99fa428ed6e114c8ed5fab7d05"),
        Stage("seasonal", "world/seasonal.json", "spawnables", 4, ("object", "script"), ("holidays", "base_chance"), "01e1db2477f51a6d47634968e907da67ae145f1f470692f18166501bb6d9c583"),
    )
}
HOLD = {
    "colliders": "requires an independently qualified same-build geometry/schema/ownership binding",
    "local-identities-residual": "requires the exact reviewed projection, geometry and supplement cohort binding",
}


def digest(path: Path) -> str:
    result = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            result.update(chunk)
    return result.hexdigest()


def canonical(value) -> bytes:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True, allow_nan=False).encode()


def key_for(value) -> str:
    return hashlib.sha256(canonical(value)).hexdigest()


def reject_constant(value):
    raise ValueError(f"invalid JSON number: {value}")


def unique_pairs(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate JSON key: {key}")
        result[key] = value
    return result


def read_json(path: Path):
    return json.loads(path.read_bytes(), parse_constant=reject_constant, object_pairs_hook=unique_pairs)


def plain(path: Path) -> None:
    for part in (path, *path.parents):
        info = part.lstat()
        if part.is_symlink() or getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT:
            raise ValueError(f"linked path not supported: {part}")


def full_path(path: Path) -> Path:
    return Path(os.path.abspath(path))


def file_tree(root: Path) -> dict[str, Path]:
    plain(root)
    files = {}
    def fail(error):
        raise error
    for base, directories, names in os.walk(root, followlinks=False, onerror=fail):
        for name in sorted(directories + names):
            path = Path(base) / name
            plain(path)
            if path.is_file():
                files[path.relative_to(root).as_posix()] = path
            elif not path.is_dir():
                raise ValueError(f"unexpected file type: {path}")
    return files


def verify_reference(root: Path) -> dict:
    root = full_path(root)
    plain(root)
    inventory, evidence = root / "inventory.json", root / "version-evidence.json"
    plain(inventory)
    plain(evidence)
    version = read_json(evidence)
    if (version.get("effectiveVersion"), version.get("steamBuildId")) != (VERSION, BUILD):
        raise ValueError("adapter unsupported for this version/build")
    if digest(inventory) != INVENTORY_PIN or digest(evidence) != VERSION_PIN:
        raise ValueError("unqualified reference inventory/evidence")
    rows = read_json(inventory)["files"]
    declared = {}
    for row in rows:
        rel = row["path"]
        candidate = Path(rel)
        if candidate.is_absolute() or ".." in candidate.parts or "\\" in rel or rel in declared:
            raise ValueError(f"invalid inventory path: {rel}")
        file = root / candidate
        plain(file)
        if not file.is_file() or file.stat().st_size != row["bytes"] or digest(file) != row["sha256"].lower():
            raise ValueError(f"reference file mismatch: {rel}")
        declared[rel] = row["sha256"].lower()
    actual = {"SCPSL_Data/" + rel for rel in file_tree(root / "SCPSL_Data")}
    if actual != {rel for rel in declared if rel.startswith("SCPSL_Data/")}:
        raise ValueError("reference dependency closure contains missing or undeclared files")
    return {"version": VERSION, "build": BUILD, "inventory_sha256": INVENTORY_PIN,
            "version_evidence_sha256": VERSION_PIN, "files": declared}


def verify_metadata(path: Path) -> str:
    path = full_path(path)
    plain(path)
    actual = digest(path)
    if actual not in QUALIFIED_METADATA_SHA256:
        raise ValueError("ordinary metadata prerequisite not qualified")
    value = read_json(path)
    if (value.get("game_version"), value.get("steam_build_id"), value.get("complete_runtime"),
        value.get("source_inventory_sha256"), value.get("unavailable")) != (
            VERSION, BUILD, False, INVENTORY_PIN.upper(), []):
        raise ValueError("ordinary metadata prerequisite version/scope mismatch")
    roles = [enum for enum in value["enums"] if enum["name"] == "PlayerRoles.RoleTypeId"]
    if len(roles) != 1 or len(roles[0]["values"]) != 33:
        raise ValueError("ordinary role enum unavailable")
    return actual


def tool_pins() -> dict:
    # Resolve declared runtime dependencies, not optional development extras.
    from packaging.requirements import Requirement

    pending = ["UnityPy", "TypeTreeGeneratorAPI"]
    packages = {}
    while pending:
        distribution = metadata.distribution(pending.pop())
        name = distribution.metadata["Name"].lower().replace("_", "-")
        if name in packages:
            continue
        if distribution.files is None:
            raise ValueError(f"unqualified tool package: {name}")
        hashes = {}
        for entry in distribution.files:
            rel = entry.as_posix()
            if ".." in Path(rel).parts or Path(rel).is_absolute():
                continue  # installation scripts outside the import root are not loaded
            file = Path(distribution.locate_file(entry))
            if not file.exists() and file.suffix == ".pyc":
                continue
            plain(file)
            if not file.is_file():
                raise ValueError(f"missing tool file: {name}/{rel}")
            hashes[rel] = digest(file)
        packages[name] = {"version": distribution.version, "files": hashes}
        for requirement in distribution.requires or ():
            spec = Requirement(requirement)
            if spec.marker is None or spec.marker.evaluate({"extra": ""}):
                pending.append(spec.name)
    return {"python": sys.version, "executable_sha256": digest(Path(sys.executable)), "packages": packages}


def source_code_pins() -> dict:
    hashes = {}
    for path in sorted(Path(__file__).parent.glob("*.py")):
        plain(path)
        hashes[path.name] = digest(path)
    return hashes


def snapshot_code(root: Path) -> dict:
    source = Path(__file__).parent
    target = root / "code" / "tools" / "asset-extract"
    target.mkdir(parents=True)
    hashes = source_code_pins()
    for path in sorted(source.glob("*.py")):
        plain(path)
        destination = target / path.name
        shutil.copyfile(path, destination)
        if digest(destination) != hashes[path.name]:
            raise ValueError(f"extractor source changed: {path.name}")
    return hashes


def records(stage: Stage, value) -> list[dict]:
    rows = value if stage.collection is None else value[stage.collection]
    if stage.mode == "chopper":
        if not isinstance(rows, dict):
            raise ValueError("invalid clip mapping")
        rows = [{"name": name, "value": body} for name, body in rows.items()]
    if not isinstance(rows, list) or not all(isinstance(row, dict) for row in rows):
        raise ValueError("invalid record collection")
    for row in rows:
        if not all(key in row for key in (*stage.keys, *stage.required)):
            raise ValueError(f"missing {stage.mode} record field")
        if not all(type(row[key]) in (str, int) for key in stage.keys):
            raise ValueError(f"invalid {stage.mode} comparison key")
    return rows


def indexed(stage: Stage, value) -> dict[tuple, list[dict]]:
    groups = defaultdict(list)
    for row in records(stage, value):
        groups[tuple(row[key] for key in stage.keys)].append(row)
    return groups


def validate(stage: Stage, value) -> None:
    rows = indexed(stage, value)
    if sum(map(len, rows.values())) != stage.count or any(len(group) != 1 for group in rows.values()):
        raise ValueError(f"{stage.mode} record count or identity ambiguity")
    if isinstance(value, dict) and any(value.get(name) for name in
                                      ("conflicts", "missing_fields", "typetree_failures", "excluded")):
        raise ValueError(f"{stage.mode} reported incomplete records")
    if stage.mode == "lockers" and value.get("conflicts") != []:
        raise ValueError("locker conflicts not validated")
    if stage.mode == "chopper" and (len(value["transitions"]) != 3 or len(value["authored_rotation"]) != 4):
        raise ValueError("incomplete chopper data")
    if stage.mode == "seasonal" and len(value["spawnpoints"]) != 53:
        raise ValueError("incomplete seasonal room data")


def qualification(stage: Stage) -> str:
    return "locker-json-indent2-crlf-v1" if stage.mode == "lockers" else "raw-v1"


def output_hashes(root: Path, stage: Stage) -> tuple[dict[str, str], dict[str, str], bytes | None]:
    files = file_tree(root)
    if set(files) != {stage.output}:
        raise ValueError("unexpected or missing stage output")
    value = read_json(files[stage.output])
    validate(stage, value)
    raw = digest(files[stage.output])
    qualified = None
    if stage.mode == "lockers":
        # The approved standalone locker verifier used indent=2 plus a trailing CRLF.
        # Preserve the extractor's raw bytes and reproduce only that exact serialization.
        qualified = (json.dumps(value, indent=2, ensure_ascii=True, allow_nan=False) + "\n").replace(
            "\n", "\r\n").encode("utf-8")
    actual = raw if qualified is None else hashlib.sha256(qualified).hexdigest()
    if stage.approved_sha256 is not None and actual != stage.approved_sha256:
        raise ValueError(f"{stage.mode} output differs from approved PB2 bytes; independent review required")
    return {stage.output: raw}, {stage.output: actual}, qualified


def open_cache(directory: Path, stage: Stage, expected_key: str | None = None) -> tuple[dict, object]:
    plain(directory)
    plain(directory / "receipt.json")
    receipt = read_json(directory / "receipt.json")
    if (receipt.get("status"), receipt.get("stage"), receipt.get("policy"), receipt.get("exit_code")) != (
        "complete_scoped", stage.mode, POLICY, 0
    ):
        raise ValueError("cache entry not complete for this scope")
    inputs = receipt["inputs"]
    if (inputs.get("stage"), inputs.get("output"), inputs.get("approved_output_sha256"),
        inputs.get("qualification")) != (stage.mode, stage.output, stage.approved_sha256, qualification(stage)):
        raise ValueError("cache stage policy mismatch")
    if (receipt["key"] != key_for(inputs) or directory.name != receipt["key"]
            or expected_key is not None and receipt["key"] != expected_key):
        raise ValueError("cache provenance mismatch")
    raw, approved, serialized = output_hashes(directory / "output", stage)
    if receipt["outputs"] != raw or receipt["qualified_outputs"] != approved:
        raise ValueError("cache raw or qualified output hash mismatch")
    expected = {"receipt.json", "stdout.log", "stderr.log", "output/" + stage.output}
    if serialized is not None:
        admitted = directory / "qualified" / stage.output
        plain(admitted)
        if admitted.read_bytes() != serialized or digest(admitted) != approved[stage.output]:
            raise ValueError("cache qualified serialization mismatch")
        expected.add("qualified/" + stage.output)
    for name in ("stdout.log", "stderr.log"):
        plain(directory / name)
        if receipt["logs"][name] != digest(directory / name):
            raise ValueError("cache log hash mismatch")
    if set(file_tree(directory)) != expected:
        raise ValueError("unexpected cache member")
    return receipt, read_json(directory / "output" / stage.output)


def write_receipt(path: Path, value) -> None:
    plain(path.parent)
    with path.open("x", encoding="utf-8", newline="\n") as stream:
        json.dump(value, stream, indent=2, sort_keys=True, allow_nan=False)
        stream.write("\n")


def resource_check(cache: Path, workers: int) -> None:
    import psutil

    memory = psutil.virtual_memory()
    if memory.available < max(6 * GIB, workers * 4 * GIB) or memory.percent >= 90:
        raise ValueError("insufficient free RAM for the admitted workers")
    if shutil.disk_usage(cache).free < 50 * GIB:
        raise ValueError("cache volume below disk floor")
    if os.name == "nt":
        for drive, limit in (("C:/", 25), ("D:/", 50)):
            if Path(drive).exists() and shutil.disk_usage(drive).free < limit * GIB:
                raise ValueError(f"{drive} below disk floor")


def run_stage(stage: Stage, inputs: dict, reference: Path, metadata_path: Path | None,
              cache: Path, invocation: Path, workers: int) -> dict:
    key = key_for(inputs)
    parent = cache / stage.mode
    parent.mkdir(exist_ok=True)
    plain(parent)
    final = parent / key
    if final.exists():
        receipt, _ = open_cache(final, stage, key)
        return {"stage": stage.mode, "status": "reused", "key": key, "path": str(final)}
    resource_check(cache, workers)
    attempt = Path(tempfile.mkdtemp(prefix=".attempt-", dir=parent))
    output = attempt / "output"
    code = invocation / "code" / "tools" / "asset-extract" / "extract.py"
    env = os.environ.copy()
    env.pop("SL_SCHEMA", None)
    if stage.mode == "roles":
        env["SL_SCHEMA"] = str(metadata_path)
    command = [sys.executable, "-I", "-B", str(code), str(reference / "SCPSL_Data"), str(output), stage.mode]
    exit_code, launch_error = None, None
    with (attempt / "stdout.log").open("xb") as stdout, (attempt / "stderr.log").open("xb") as stderr:
        try:
            result = subprocess.run(command, cwd=invocation / "code", env=env, stdout=stdout, stderr=stderr,
                                    timeout=STAGE_TIMEOUT_SECONDS)
            exit_code = result.returncode
        except subprocess.TimeoutExpired:
            launch_error = f"extractor exceeded {STAGE_TIMEOUT_SECONDS} seconds"
        except OSError as error:
            launch_error = f"extractor launch failed: {error}"
    receipt = {"stage": stage.mode, "policy": POLICY, "key": key, "inputs": inputs,
               "exit_code": exit_code, "status": "failed",
               "logs": {name: digest(attempt / name) for name in ("stdout.log", "stderr.log")}}
    try:
        if launch_error:
            raise ValueError(launch_error)
        if exit_code != 0:
            raise ValueError(f"extractor exited {exit_code}")
        raw, approved, serialized = output_hashes(output, stage)
        receipt["outputs"] = raw
        receipt["qualified_outputs"] = approved
        if serialized is not None:
            admitted = attempt / "qualified" / stage.output
            admitted.parent.mkdir(parents=True)
            with admitted.open("xb") as stream:
                stream.write(serialized)
        if (stage.mode == "roles" and verify_metadata(metadata_path) != inputs["ordinary_metadata_sha256"]):
            raise ValueError("metadata prerequisite changed")
    except (OSError, ValueError, KeyError, TypeError) as error:
        receipt["error"] = str(error)
        write_receipt(attempt / "receipt.json", receipt)
        return {"stage": stage.mode, "status": "failed", "path": str(attempt), "error": receipt["error"]}
    return {"stage": stage.mode, "status": "candidate", "attempt": attempt, "final": final, "receipt": receipt}


def finish_candidate(candidate: dict, verified: bool) -> dict:
    if candidate["status"] != "candidate":
        return candidate
    attempt, final, receipt = candidate["attempt"], candidate["final"], candidate["receipt"]
    if not verified or final.exists():
        receipt["error"] = "input changed or cache collision; unpublished attempt retained"
        write_receipt(attempt / "receipt.json", receipt)
        return {"stage": receipt["stage"], "status": "hold", "path": str(attempt), "error": receipt["error"]}
    receipt["status"] = "complete_scoped"
    write_receipt(attempt / "receipt.json", receipt)
    os.rename(attempt, final)
    return {"stage": receipt["stage"], "status": "complete_scoped", "key": receipt["key"], "path": str(final)}


def stage_inputs(common: dict, stage: Stage, metadata_pin: str | None) -> dict:
    return {**common, "stage": stage.mode, "output": stage.output,
            "approved_output_sha256": stage.approved_sha256, "qualification": qualification(stage),
            "ordinary_metadata_sha256": metadata_pin if stage.mode == "roles" else None}


def run(args) -> int:
    reference, cache = full_path(args.reference), full_path(args.cache)
    if not cache.is_dir():
        raise ValueError("create a separate private cache directory first")
    plain(cache)
    if cache == reference or reference in cache.parents or Path(__file__).resolve().parents[2] in cache.parents:
        raise ValueError("cache must be outside reference and source checkout")
    closure = verify_reference(reference)
    stages = list(dict.fromkeys(args.stage))
    if "roles" in stages:
        if args.ordinary_metadata is None:
            raise ValueError("roles requires the exact ordinary metadata report")
        args.ordinary_metadata = full_path(args.ordinary_metadata)
        metadata_pin = verify_metadata(args.ordinary_metadata)
    else:
        metadata_pin = None
    resource_check(cache, args.workers)
    invocation = Path(tempfile.mkdtemp(prefix="invocation-", dir=cache))
    code = snapshot_code(invocation)
    tools = tool_pins()
    common = {"policy": POLICY, "reference": closure, "code": code, "tools": tools}
    def execute(name):
        if name in HOLD:
            return {"stage": name, "status": "hold", "error": HOLD[name]}
        stage = STAGES[name]
        inputs = stage_inputs(common, stage, metadata_pin)
        try:
            return run_stage(stage, inputs, reference, args.ordinary_metadata, cache, invocation, args.workers)
        except (OSError, ValueError, KeyError, TypeError) as error:
            return {"stage": name, "status": "hold", "error": str(error)}
    with ThreadPoolExecutor(max_workers=args.workers) as executor:
        candidates = list(executor.map(execute, stages))
    verified = True
    if any(row["status"] == "candidate" for row in candidates):
        try:
            code_dir = invocation / "code" / "tools" / "asset-extract"
            verified = (verify_reference(reference) == closure
                        and {name: digest(file) for name, file in file_tree(code_dir).items()} == code
                        and tool_pins() == tools)
        except (OSError, ValueError, KeyError, TypeError):
            verified = False
    results = [finish_candidate(candidate, verified) for candidate in candidates]
    write_receipt(invocation / "batch.json", {"complete_runtime": False, "results": results})
    print(json.dumps(results, indent=2))
    return 0 if all(row["status"] in ("complete_scoped", "reused") for row in results) else 1


GEOMETRY_RECEIPT_PIN = "59d6791bde13f66b8ccd79594ff30bc948bab9ffff37c1ca5af854ce420c7116"
GEOMETRY_FILES = (
    "extract.stderr.txt", "extract.stdout.txt", "schema/schema.json",
    "world/chopper.json", "world/colliders.json", "world/elevators.json", "world/mapgen.json",
)


def verify_geometry(directory: Path) -> dict:
    files = file_tree(directory)
    if set(files) != {*GEOMETRY_FILES, "receipt.json"}:
        raise ValueError("geometry receipt directory members differ")
    if digest(files["receipt.json"]) != GEOMETRY_RECEIPT_PIN:
        raise ValueError("unqualified historical geometry receipt")
    receipt = read_json(files["receipt.json"])
    if receipt["scope"] != "geometry-only; not shipping dataset" or receipt["exitcode"] != 0:
        raise ValueError("historical geometry extraction was not successful")
    approved = {}
    for row in receipt["files"]:
        original = row["path"].replace("\\", "/")
        matches = [name for name in GEOMETRY_FILES if original.endswith("/" + name)]
        if len(matches) != 1 or matches[0] in approved:
            raise ValueError("unexpected or duplicate historical geometry member")
        name = matches[0]
        actual = files[name]
        pin = row["sha256"].lower()
        if actual.stat().st_size != row["size"] or digest(actual) != pin:
            raise ValueError(f"historical geometry member mismatch: {name}")
        approved[name] = pin
    if set(approved) != set(GEOMETRY_FILES) or approved["schema/schema.json"] != receipt["schemaSha256"].lower():
        raise ValueError("incomplete historical geometry input binding")
    return {"receipt_sha256": GEOMETRY_RECEIPT_PIN, "extractor_git": receipt["extractorGit"],
            "extractor_sha256": receipt["extractorSha256"].lower(),
            "schema_sha256": receipt["schemaSha256"].lower(), "files": approved}


def adopt_geometry(args) -> int:
    reference, geometry, output = map(full_path, (args.reference, args.geometry, args.output))
    checkout = Path(__file__).resolve().parents[2]
    plain(output.parent)
    if any(output == root or root in output.parents for root in (reference, geometry, checkout)):
        raise ValueError("write adoption receipt outside reference, geometry and source checkout")
    closure = verify_reference(reference)
    binding = verify_geometry(geometry)
    inputs = {"policy": POLICY, "reference": closure, "geometry": binding}
    # This is an adoption of independently reviewed bytes, not a new extractor invocation.
    # Keep the original data path explicit; never copy it into a stock runtime tree.
    write_receipt(output, {"stage": "colliders", "status": "adopted_scoped",
                           "complete_runtime": False, "key": key_for(inputs),
                           "inputs": inputs, "geometry_root": str(geometry)})
    return 0


def compare_records(stage: Stage, before, after) -> dict:
    left, right = indexed(stage, before), indexed(stage, after)
    result = {"added": [], "removed": [], "changed": [], "unchanged": [], "ambiguous": []}
    for key in sorted(left.keys() | right.keys(), key=canonical):
        a, b = left.get(key, []), right.get(key, [])
        if len(a) > 1 or len(b) > 1:
            result["ambiguous"].append({"key": key, "before": len(a), "after": len(b)})
        elif not a:
            result["added"].append(key)
        elif not b:
            result["removed"].append(key)
        elif a[0] == b[0]:
            result["unchanged"].append(key)
        else:
            fields = sorted(field for field in a[0].keys() | b[0].keys()
                            if field not in a[0] or field not in b[0] or a[0][field] != b[0][field])
            result["changed"].append({"key": key, "fields": fields})
    return result


def compare(args) -> int:
    stage = STAGES[args.stage]
    closure = verify_reference(full_path(args.reference))
    metadata_pin = None
    if stage.mode == "roles":
        if args.ordinary_metadata is None:
            raise ValueError("roles comparison requires the exact ordinary metadata report")
        metadata_pin = verify_metadata(full_path(args.ordinary_metadata))
    common = {"policy": POLICY, "reference": closure, "code": source_code_pins(), "tools": tool_pins()}
    expected_key = key_for(stage_inputs(common, stage, metadata_pin))
    first, a = open_cache(full_path(args.before), stage, expected_key)
    second, b = open_cache(full_path(args.after), stage, expected_key)
    delta = compare_records(stage, a, b)
    report = {"scope": stage.mode, "complete_runtime": False, "policy": POLICY,
              "before": first["inputs"]["reference"]["version"],
              "after": second["inputs"]["reference"]["version"],
              "comparison": "literal record field changes; raw identifiers may churn",
              "records": delta}
    write_receipt(full_path(args.output), report)
    return int(bool(delta["ambiguous"]))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    run_parser = commands.add_parser("run")
    run_parser.add_argument("--reference", type=Path, required=True)
    run_parser.add_argument("--cache", type=Path, required=True)
    run_parser.add_argument("--ordinary-metadata", type=Path)
    run_parser.add_argument("--stage", choices=(*STAGES, *HOLD), action="append", required=True)
    run_parser.add_argument("--workers", type=int, choices=(1, 2), default=1)
    adopt_parser = commands.add_parser("adopt-geometry")
    for name in ("reference", "geometry", "output"):
        adopt_parser.add_argument("--" + name, type=Path, required=True)
    compare_parser = commands.add_parser("compare")
    compare_parser.add_argument("--stage", choices=STAGES, required=True)
    compare_parser.add_argument("--reference", type=Path, required=True)
    compare_parser.add_argument("--ordinary-metadata", type=Path)
    for name in ("before", "after", "output"):
        compare_parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    try:
        if args.command == "run":
            return run(args)
        if args.command == "adopt-geometry":
            return adopt_geometry(args)
        return compare(args)
    except (ValueError, OSError, KeyError, TypeError, ImportError) as error:
        print(f"extraction held: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
