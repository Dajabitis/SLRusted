"""Private PB2 FullParity decision gate. Never starts a server, contacts services, or uploads data."""
import argparse
import hashlib
import io
import importlib.util
import json
from pathlib import Path
import re
import subprocess
import sys
import types

BUILD = "27538155"
SCOPE = "PB2 default native workspace and doctests, isolated server, original client"
# Independently reviewed private result-manifest digests, not arbitrary supplied receipts.
# A positive decision needs a later review of the actual captures; there is no CLI trust flag.
REVIEWED_RESULT_MANIFESTS = frozenset()
STEPS = ("private_data", "workspace_coverage", "windows_strict", "linux_strict", "windows_native", "linux_native",
         "windows_lifecycle", "linux_lifecycle", "windows_original_client", "linux_original_client")
CLIENT = {"join", "spawn", "map_interaction", "pickup", "late_join", "reconnect", "round_restart"}
LIFECYCLE = {"loopback_start", "round_restart", "clean_stop"}


class Blocked(Exception):
    pass


def require(ok, message):
    if not ok:
        raise ValueError(message)


def need(ok, message):
    if not ok:
        raise Blocked(message)


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def load_module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def identity(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()).hexdigest()


def verified_source(checkout, revision, relative):
    file = checkout / relative
    need(file.is_file(), "candidate is missing a required validation tool/source")
    expected = subprocess.check_output(["git", "show", revision + ":" + relative], cwd=checkout, timeout=30)
    raw = file.read_bytes()
    require(raw.replace(b"\r\n", b"\n") == expected.replace(b"\r\n", b"\n"),
            "candidate validation tool/source differs from committed bytes")
    return raw


def unique_object(pairs):
    out = {}
    for key, value in pairs:
        require(key not in out, "duplicate JSON key")
        out[key] = value
    return out


def parsed(raw):
    return json.loads(raw.decode("utf-8-sig"), object_pairs_hook=unique_object)


def binary_platform(header_bytes):
    with io.BytesIO(header_bytes) as stream:
        first = stream.read(64)
        if len(first) == 64 and first[:6] == b"\x7fELF\x02\x01" and first[18:20] == b"\x3e\x00":
            return "linux"
        if len(first) == 64 and first[:2] == b"MZ":
            offset = int.from_bytes(first[60:64], "little")
            require(64 <= offset <= 16 * 1024 * 1024, "invalid PE header offset")
            stream.seek(offset)
            header = stream.read(26)
            if header.startswith(b"PE\0\0\x64\x86") and header[24:26] == b"\x0b\x02":
                return "windows"
    raise ValueError("unrecognized 64-bit platform executable")


def evaluate(args):
    checkout = args.checkout.resolve(strict=True)
    source = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=checkout, text=True, timeout=30).strip()
    report = {"scope": SCOPE, "build": BUILD, "candidate": source, "full_parity": "BLOCKED",
              "stages": dict.fromkeys(STEPS, "NOT RUN"), "performed_product_tests_this_command": False}
    stage = "private_data"
    try:
        # Run the existing authoritative pin/shape gate itself. A handwritten admission JSON is not input.
        admission_tool = verified_source(checkout, source, "tools/private-data-admission/admit.py")
        cmd = [sys.executable, "-I", "-B", "-", "--inventory", str(args.inventory.resolve()),
               "--ordinary-root", str(args.ordinary_root.resolve())]
        if args.authority_root:
            cmd += ["--authority-root", str(args.authority_root.resolve())]
        call = subprocess.run(cmd, check=False, capture_output=True, input=admission_tool, timeout=180, cwd=checkout)
        a = parsed(call.stdout)
        if call.returncode == 2 and a.get("status") == "BLOCKED":
            report["unadmitted"] = a["unadmitted"]
            raise Blocked("no independently admitted same-build runtime pair")
        require(call.returncode == 0 and a["status"] == "INPUTS_VERIFIED" and not a["unadmitted"]
                and a["steam_build"] == BUILD and len(a["files"]) == 7, "private data rejected or admission failed")
        fingerprint = identity({key: a[key] for key in ("version", "steam_build", "source_inventory_sha256", "files")})
        report.update(data_identity=fingerprint)
        report["stages"][stage] = "INPUTS VERIFIED"
        stage = "workspace_coverage"
        need(args.evidence is not None, "two-platform inventories, native runs and original-client capture required")
        evidence = args.evidence.resolve(strict=True)
        manifest_path = evidence / "result-manifest.json"
        need(manifest_path.is_file(), "no private result manifest")
        require(manifest_path.resolve(strict=True).parent == evidence, "result manifest outside evidence directory")
        manifest_raw = manifest_path.read_bytes()
        need(hashlib.sha256(manifest_raw).hexdigest() in REVIEWED_RESULT_MANIFESTS,
             "private results have not been independently reviewed")
        bundle = parsed(manifest_raw)
        require(bundle["candidate"] == source and bundle["steam_build"] == BUILD and bundle["data_identity"] == fingerprint
                and bundle["scope"] == SCOPE and bundle["no_central"] is True and bundle["no_listing"] is True,
                "reviewed result manifest candidate/data/scope mismatch")

        def artifact(name, keep=None):
            # Hash and retain bytes from the same open stream. A renamed or rewritten file can
            # never contribute unverified content to the decision. Opaque captures need no RAM.
            require(isinstance(name, str) and re.fullmatch(r"[a-zA-Z0-9._-]+", name)
                    and name not in {".", ".."}, "invalid evidence filename")
            path = evidence / name
            require(path.resolve(strict=True).parent == evidence and path.is_file(), "invalid evidence location")
            h, data = hashlib.sha256(), bytearray()
            with path.open("rb") as stream:
                for chunk in iter(lambda: stream.read(1024 * 1024), b""):
                    h.update(chunk)
                    if keep is None:
                        data.extend(chunk)
                    elif len(data) < keep:
                        data.extend(chunk[:keep - len(data)])
            actual = h.hexdigest()
            require(actual == bundle["files"][name], "private evidence digest mismatch")
            return bytes(data), actual

        def text_file(name):
            return artifact(name)[0].decode("utf-8-sig").replace("\r\n", "\n")

        # Execute exactly the committed bytes that were checked, never a later reopening.
        coverage = types.ModuleType("coverage_check")
        compiler = verified_source(checkout, source, "tools/ci-test-coverage.py")
        exec(compile(compiler, "ci-test-coverage.py", "exec"), coverage.__dict__)
        win_bytes, wh = artifact("windows-inventory.json")
        linux_bytes, lh = artifact("linux-inventory.json")
        windows, linux = parsed(win_bytes), parsed(linux_bytes)
        manifest = parsed(artifact("coverage-manifest.json")[0])
        require(manifest["commit"] == source and manifest["scope"] == SCOPE and bool(manifest["rows"]),
                "not the complete nominated workspace scope/revision")
        c = coverage.validate(windows, linux, manifest, {"windows": wh, "linux": lh})
        require(c["classification_coverage"] == "COMPLETE_FOR_SUPPLIED_SCOPE" and not c["errors"],
                "workspace inventory coverage drift or unresolved declarations")
        report["stages"][stage] = "INVENTORY VERIFIED"
        core = load_module("core_accept", Path(__file__).resolve().parents[1] / "core-ci/core.py")
        enrolled = parsed(verified_source(checkout, source, "tools/core-ci/catalog.json"))["targets"]
        policy_exclusions = {(r["package"], r["kind"], r["name"], n): cat for r in enrolled
                             for cat in ("helper_only", "excluded_by_project_scope", "manual_benchmark")
                             for n in r.get(cat, [])}
        binaries = {}
        for os_name in ("windows", "linux"):
            header, binary_sha = artifact(bundle["server_executables"][os_name], keep=16 * 1024 * 1024 + 26)
            require(binary_platform(header) == os_name, "server artifact platform mismatch")
            binaries[os_name] = binary_sha
        require(len(set(binaries.values())) == 2, "one artifact cannot substantiate both platforms")
        primary_captures = set()
        for stage in STEPS[2:]:
            receipt = parsed(artifact(stage + ".json")[0])
            require(receipt["candidate"] == source and receipt["steam_build"] == BUILD
                    and receipt["data_identity"] == fingerprint and receipt["stage"] == stage
                    and receipt["status"] == "PASS", "required stage not passed on this candidate and data")
            platforms = {stage.split("_")[0]}
            require(receipt["platform"] in platforms
                    and receipt["server_executable_sha256"] == binaries[receipt["platform"]],
                    "wrong platform or server artifact for this witness")
            primary = receipt["primary_capture"]
            require(primary in receipt["raw_evidence"], "no primary event capture")
            _, primary_digest = artifact(primary, keep=0)
            require(primary_digest not in primary_captures, "one witness cannot prove independent stages")
            primary_captures.add(primary_digest)
            require(bool(receipt["raw_evidence"]), "missing primary receipt")
            for name in receipt["raw_evidence"]:
                if name != primary:
                    artifact(name, keep=0)
            if stage.endswith("_strict"):
                require(receipt["environment"]["SLRUSTED_STRICT_FIXTURES"] == "1"
                        and receipt["exit"] == 0 and text_file(receipt["rc"]).strip() == "0", "strict preflight was not physically executed in required mode")
                core.verify_run(text_file(receipt["stdout"]),
                                text_file(receipt["stderr"]),
                                ["strict_release_workspace_fixtures"])
            elif stage.endswith("_native"):
                platform = stage.split("_")[0]
                inventory = (windows if platform == "windows" else linux)["rows"]
                full = {identity(coverage.compound_key(row)) for row in inventory}
                allowed = {identity(coverage.compound_key(row)): cat for row in inventory
                           if len(row["target_kind"]) == 1 and (cat := policy_exclusions.get(
                               (row["package"], row["target_kind"][0], row["target"], row["name"])))}
                require(receipt["policy_exclusions"] == allowed, "omitted/extra/unreviewed scope exemption")
                required = full - set(allowed)
                report.setdefault("policy_exclusions", {})[platform] = allowed
                passed = receipt["passed_case_ids"]
                require(isinstance(passed, list) and bool(required) and len(passed) == len(set(passed))
                        and set(passed) == required and receipt["failed"] == receipt["skipped"] == 0,
                        "native compound case membership differs or cases failed/skipped")
                require(receipt["strict_fixtures"] is True and receipt["scope_conflicts"] == [],
                        "scope conflict, blocked case, or non-strict execution")
                by_id = {identity(coverage.compound_key(row)): row for row in inventory}
                observed = set()
                raw_batches = set()
                for batch in receipt["batches"]:
                    ids = batch["case_ids"]
                    require(isinstance(ids, list) and ids and len(ids) == len(set(ids)) and set(ids) <= required
                            and not observed.intersection(ids), "duplicate, unknown or empty physical batch")
                    cases = [by_id[i] for i in ids]
                    same = {(r["package"], r["target"], tuple(r["target_kind"]), r.get("observed_kind")) for r in cases}
                    require(len(same) == 1, "one physical batch claimed multiple harnesses")
                    stdout = batch["stdout"]
                    require(stdout not in raw_batches and text_file(batch["rc"]).strip() == "0",
                            "reused physical output or nonzero exit")
                    raw_batches.add(stdout)
                    output = text_file(stdout)
                    if cases[0].get("observed_kind") == "doc":
                        output = output.replace("\\", "/")
                    core.verify_run(output, text_file(batch["stderr"]),
                                    [r["name"] for r in cases])
                    observed.update(ids)
                require(observed == required, "one or more required cases have no physical batch proof")
                report.setdefault("native_passed", {})[platform] = len(passed)
            else:
                required = CLIENT if stage.endswith("_original_client") else LIFECYCLE
                require(receipt.get("loopback_only") is True, "runtime witness is not local and isolated")
                if stage.endswith("_original_client"):
                    require(receipt.get("original_unmodified_client") is True and receipt["client_version"] == a["version"],
                            "matching original-client witness missing")
                require(all(receipt["scenarios"].get(scenario) == "PASS" for scenario in required),
                        "required client or lifecycle scenario missing/not passed")
            report["stages"][stage] = "PASS"
        report["full_parity"] = "PASS"
        report["performance_parity"] = "NOT EVALUATED"
        report["redistribution_authorized"] = False
    except Blocked as err:
        report["stages"][stage] = "BLOCKED"
        report["reason"] = str(err)
        report["not_run_blocked_by"] = {s: stage for s in STEPS if report["stages"][s] == "NOT RUN"}
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as err:
        report["full_parity"] = report["stages"][stage] = "FAIL"
        report["reason"] = str(err)
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--checkout", type=Path, default=Path(__file__).resolve().parents[2])
    parser.add_argument("--inventory", type=Path, required=True)
    parser.add_argument("--ordinary-root", type=Path, required=True)
    parser.add_argument("--authority-root", type=Path)
    parser.add_argument("--evidence", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    try:
        report = evaluate(args)
    except (OSError, ValueError, subprocess.SubprocessError) as err:
        report = {"full_parity": "FAIL", "reason": str(err)}
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_bytes((json.dumps(report, indent=2, sort_keys=True) + "\n").encode())
    print(f"{report['full_parity']}: {args.out}")
    return {"PASS": 0, "BLOCKED": 2, "FAIL": 1}[report["full_parity"]]


if __name__ == "__main__":
    sys.exit(main())
