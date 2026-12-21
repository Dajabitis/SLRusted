"""Read-only strict scorer for the source-only Named AudioLogPlaybackStarted witness.

This script never launches a process. It binds the actual supplied stdout/stderr/witness/exit
paths to a launch manifest that pins the exact process argv/selector/exit, resource guard and
SHA-256 hashes of supplied logs and pinned input artifacts.
"""
import argparse
import hashlib
import json
import re
import subprocess
from pathlib import Path

SELECTOR = (
    "slforge::tests::public_api::audio_log_named_fixture::"
    "installed_audio_log_playback_delivers_only_new_stock_playbacks"
)
REQUIRED_ARGV_TAIL = ["--exact", "--ignored", "--nocapture", "--test-threads=1"]
COMMON_PHASES = [
    "initial-cooldown",
    "outside-reach-open-cooldown",
    "wrong-collider-open-cooldown",
    "stock-new-playback",
    "during-playback-duplicate",
    "join-replay-mid-clip",
    "post-join-duplicate",
    "join-after-playback-no-history",
    "cooldown-tail-duplicate",
    "stock-second-playback",
    "owner-update-not-duplicate",
]
ACTIVE_EXTRA = [
    "reload",
    "scene-rebuild-join",
    "stale-old-log-id",
    "fresh-log-new-generation",
]
MANIFEST_KEYS = {"version", "head", "selector", "case", "process", "guard", "hashes", "inputs"}
HASH_ROLES = {"stdout", "stderr", "witness", "exit"}
SHA256_RE = re.compile(r"[0-9a-f]{64}")


def need(condition, message):
    if not condition:
        raise ValueError(message)


def read_text(path, label):
    need(path.is_file(), f"missing {label}: {path}")
    try:
        return path.read_text(encoding="utf-8-sig")
    except (OSError, UnicodeDecodeError) as error:
        raise ValueError(f"cannot read {label} {path}: {error}") from error


def file_sha256(path):
    digest = hashlib.sha256()
    try:
        with path.open("rb") as handle:
            for chunk in iter(lambda: handle.read(1 << 20), b""):
                digest.update(chunk)
    except OSError as error:
        raise ValueError(f"cannot hash {path}: {error}") from error
    return digest.hexdigest()


def valid_number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def load_manifest(path):
    text = read_text(path, "launch manifest")
    try:
        manifest = json.loads(text)
    except json.JSONDecodeError as error:
        raise ValueError(f"invalid launch manifest JSON: {error}") from error
    need(isinstance(manifest, dict) and set(manifest) == MANIFEST_KEYS,
         "manifest must be an object with exact keys version/head/selector/case/process/guard/hashes/inputs")
    need(manifest["version"] == 1 and not isinstance(manifest["version"], bool),
         "manifest version must be 1")
    head = manifest["head"]
    need(isinstance(head, str) and re.fullmatch(r"[0-9a-f]{40}", head) is not None,
         "manifest head must be 40 lowercase hex characters")
    need(manifest["selector"] == SELECTOR, "manifest selector differs from exact selector")
    need(manifest["case"] in ("active", "idle", "off"), "manifest case must be active/idle/off")

    process = manifest["process"]
    need(isinstance(process, dict) and set(process) == {"argv", "exit"},
         "manifest process must have exact keys argv/exit")
    argv = process["argv"]
    need(isinstance(argv, list) and len(argv) == 6 and all(isinstance(item, str) and item for item in argv),
         "process argv must be [absolute-test-binary, selector, exact flags]")
    need(Path(argv[0]).is_absolute(), "process argv[0] must be an absolute path")
    need(argv[1:] == [SELECTOR, *REQUIRED_ARGV_TAIL],
         "process argv selector or exact/ignored/nocapture/test-threads flags mismatch")
    need(type(process["exit"]) is int and process["exit"] == 0,
         "manifest process exit must be integer 0")

    guard = manifest["guard"]
    need(isinstance(guard, dict) and set(guard) == {"ok", "c_free_gib", "d_free_gib", "ram_percent"},
         "guard must have exact keys ok/c_free_gib/d_free_gib/ram_percent")
    need(guard["ok"] is True, "guard ok must be true")
    for key, minimum in (("c_free_gib", 25.0), ("d_free_gib", 50.0)):
        need(valid_number(guard[key]) and guard[key] >= minimum,
             f"guard {key} must be numeric and >= {minimum}")
    need(valid_number(guard["ram_percent"]) and 0.0 <= guard["ram_percent"] <= 90.0,
         "guard ram_percent must be numeric in 0..90")

    hashes = manifest["hashes"]
    need(isinstance(hashes, dict) and set(hashes) == HASH_ROLES,
         "manifest hashes must pin exact roles stdout/stderr/witness/exit")
    for role, digest in hashes.items():
        need(isinstance(digest, str) and SHA256_RE.fullmatch(digest) is not None,
             f"manifest hash for {role} must be 64 lowercase hex characters")

    inputs = manifest["inputs"]
    need(isinstance(inputs, dict) and bool(inputs), "manifest inputs must pin non-empty artifact paths")
    for raw_path, digest in inputs.items():
        need(isinstance(raw_path, str) and Path(raw_path).is_absolute(),
             "every pinned input key must be an absolute path")
        need(isinstance(digest, str) and SHA256_RE.fullmatch(digest) is not None,
             f"bad input sha256 for {raw_path}")
    need(argv[0] in inputs, "process argv[0] must be hash-pinned in manifest inputs")
    return manifest


def verify_checkout(head):
    repo = Path(__file__).resolve().parents[3]
    try:
        actual = subprocess.check_output(
            ["git", "-C", str(repo), "rev-parse", "HEAD"], timeout=10, stderr=subprocess.STDOUT
        ).decode("utf-8", "replace").strip()
        dirty = subprocess.check_output(
            ["git", "-C", str(repo), "status", "--porcelain"], timeout=10, stderr=subprocess.STDOUT
        ).decode("utf-8", "replace").strip()
    except (OSError, subprocess.SubprocessError) as error:
        raise ValueError(f"cannot verify reviewed checkout: {error}") from error
    need(actual == head, f"reviewed checkout HEAD {actual} differs from manifest head {head}")
    need(not dirty, "reviewed checkout worktree is dirty")


def verify_inputs(inputs):
    for raw_path, expected in inputs.items():
        path = Path(raw_path)
        need(path.is_file(), f"missing pinned input: {path}")
        need(file_sha256(path) == expected, f"pinned input hash mismatch: {path}")


def score(stdout_path, stderr_path, witness_path, exit_path, case, manifest):
    need(case in ("active", "idle", "off"), "unexpected case")
    need(manifest["case"] == case, "manifest case differs from --case")
    for label, path in (("stdout", stdout_path), ("stderr", stderr_path),
                        ("witness", witness_path), ("exit", exit_path)):
        need(path.is_file(), f"missing supplied {label} path: {path}")

    supplied = {
        "stdout": file_sha256(stdout_path),
        "stderr": file_sha256(stderr_path),
        "witness": file_sha256(witness_path),
        "exit": file_sha256(exit_path),
    }
    for role, expected in manifest["hashes"].items():
        need(supplied[role] == expected,
             f"supplied {role} sha256 mismatch: {supplied[role]} != {expected}")

    exit_text = read_text(exit_path, "exit file")
    need(re.fullmatch(r"-?\d+\s*", exit_text) is not None,
         "exit file must contain exactly one integer")
    exit_code = int(exit_text.strip())
    need(exit_code == 0, f"process exit code {exit_code} != 0")
    need(exit_code == manifest["process"]["exit"], "exit file differs from manifest process.exit")

    stderr_text = read_text(stderr_path, "stderr log")
    stderr_lower = stderr_text.lower()
    for forbidden in ("panicked at", "unhandled exception", "test result: failed"):
        need(forbidden not in stderr_lower, f"fatal marker in supplied stderr: {forbidden}")

    stdout_text = read_text(stdout_path, "stdout log")
    witness = read_text(witness_path, "witness log").splitlines()
    need(len(re.findall(rf"^test {re.escape(SELECTOR)} \.\.\. ", stdout_text, re.M)) == 1,
         "exact selector invocation must appear exactly once")
    need(len(re.findall(r"^test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; "
                        r"\d+ filtered out; finished in \d+\.\d+s$", stdout_text, re.M)) == 1,
         "missing exact single-test libtest result")
    need(len(re.findall(r"^test result:", stdout_text, re.M)) == 1,
         "unexpected extra libtest result line")

    phases = []
    pass_rows = []
    for raw in stdout_text.splitlines():
        if "AUDIO_LOG_NAMED_" not in raw:
            continue
        index = raw.index("AUDIO_LOG_NAMED_")
        prefix = raw[:index]
        need(prefix in ("", f"test {SELECTOR} ... "),
             f"unexpected prefix before AudioLog marker: {prefix!r}")
        line = raw[index:]
        if line.startswith("AUDIO_LOG_NAMED_PHASE "):
            phases.append((line.removeprefix("AUDIO_LOG_NAMED_PHASE "), []))
        elif line.startswith("AUDIO_LOG_NAMED_NATIVE "):
            need(phases, "native row before a phase")
            phases[-1][1].append(line.removeprefix("AUDIO_LOG_NAMED_NATIVE "))
        elif line.startswith("AUDIO_LOG_NAMED_PASS "):
            pass_rows.append(line.removeprefix("AUDIO_LOG_NAMED_PASS "))
        else:
            raise ValueError(f"unknown AudioLog marker line: {line}")

    expected_phases = list(COMMON_PHASES)
    if case == "active":
        expected_phases += ACTIVE_EXTRA
    expected_phases += ["post-stop-native-only"]
    need([name for name, _ in phases] == expected_phases, "wrong exact phase order")
    need(len(pass_rows) == 1, "missing single terminal marker")

    rows = [row for _, values in phases for row in values]
    counts = {name: values for name, values in phases}
    if case == "active":
        need(len(rows) == 4, "active plan requires 4 native facts")
        first, second, fresh, stopped = rows
        need(first == second and fresh == stopped and first != fresh, "active id grouping")
        need(first.isdigit() and fresh.isdigit() and int(first) > 0 and int(fresh) > 0,
             "active net ids must be positive decimal")
        expected_trace = [
            "enable", f"typed;{first}", f"typed;{second}", "disable", "enable",
            f"typed;{fresh}", "disable",
        ]
        deliveries = 3
        native_count = 4
        need(counts["stock-new-playback"] == [first], "first playback phase")
        need(counts["stock-second-playback"] == [second], "second playback phase")
        need(counts["fresh-log-new-generation"] == [fresh], "fresh log phase")
        need(counts["post-stop-native-only"] == [stopped], "post-stop native-only phase")
    else:
        need(len(rows) == 3, "idle/disposed plan requires 3 native facts")
        id_a, id_b, id_c = rows
        need(id_a == id_b == id_c and id_a.isdigit() and int(id_a) > 0, "silent id grouping")
        expected_trace = ["enable", "disable"] if case == "idle" else ["enable", "disposed", "disable"]
        deliveries = 0
        native_count = 3
        need(counts["stock-new-playback"] == [id_a], "first playback phase")
        need(counts["stock-second-playback"] == [id_b], "second playback phase")
        need(counts["post-stop-native-only"] == [id_c], "post-stop native-only phase")
    for name in expected_phases:
        if name not in ("stock-new-playback", "stock-second-playback",
                        "fresh-log-new-generation", "post-stop-native-only"):
            need(counts[name] == [], f"unexpected native fact in {name}")
    need(not any(row.startswith("typed;") for row in witness) or case == "active",
         "managed typed row outside active")
    need(witness == expected_trace, "managed trajectory mismatch")
    need(pass_rows[0] == f"case={case} deliveries={deliveries}", "terminal marker mismatch")
    return {
        "case": case,
        "head": manifest["head"],
        "selector": SELECTOR,
        "process_exit": exit_code,
        "guard": manifest["guard"],
        "hashes": supplied,
        "pinned_inputs": len(manifest["inputs"]),
        "native_count": native_count,
        "typed_count": deliveries,
        "native": rows,
        "managed": expected_trace,
        "deliveries": deliveries,
        "phases": expected_phases,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("stdout", "stderr", "witness", "exit", "manifest"):
        parser.add_argument("--" + key, type=Path, required=True)
    parser.add_argument("--case", choices=["active", "idle", "off"], required=True)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    try:
        manifest = load_manifest(args.manifest)
        need(manifest["case"] == args.case, "manifest case differs from --case")
        verify_checkout(manifest["head"])
        verify_inputs(manifest["inputs"])
        result = score(args.stdout, args.stderr, args.witness, args.exit, args.case, manifest)
    except ValueError as error:
        raise SystemExit(f"FAIL: {error}") from error
    text = json.dumps(result, sort_keys=True)
    if args.output:
        try:
            args.output.write_text(text + "\n", encoding="utf-8")
        except OSError as error:
            raise SystemExit(f"FAIL: cannot write output {args.output}: {error}") from error
    print(text)


if __name__ == "__main__":
    main()
