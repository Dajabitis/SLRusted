#!/usr/bin/env python3
"""SLForge benchmark reporting tool (Python 3 standard library only).

The tool validates raw-result envelopes produced by the benchmark harnesses,
computes metrics only from real ``MEASURED`` samples, and refuses to turn
``NOT RUN``/``INVALID``/synthetic data into performance evidence.

It never creates a raw result. Every number printed here is derived from the
samples in a validated ``MEASURED`` envelope; ``NOT RUN`` results produce no
numeric output at all.

See ``docs/bench/REPORTING.md`` for the protocol.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import sys
from pathlib import Path
from typing import Any, Iterable

SUITE = "slforge-bench"
SCHEMA_VERSION = 1
DOMAINS = ("event", "interop", "scheduler", "lifecycle")
LANES = ("legacy", "nextgen")
PHASES = ("cold", "warm")
STATUSES = ("MEASURED", "INVALID", "NOT RUN")
ALLOCATION_KINDS = ("thread-net", "process-total")
PERCENTILES = (50, 95, 99)

# Environment fields that must match between compared lanes. ``processId`` and
# ``commandLine`` are expected to differ and are deliberately excluded; the
# full environment is still retained in each raw result.
ENVIRONMENT_FINGERPRINT_KEYS = (
    "os",
    "arch",
    "processArch",
    "runtime",
    "processorCount",
    "jit",
    "gc",
)


class GuardError(ValueError):
    """A structural or comparison guard rejected the input."""


class NotReportable(GuardError):
    """The envelope is valid but is not performance evidence (e.g. NOT RUN)."""


# ---------------------------------------------------------------------------
# Canonical inputs digest
# ---------------------------------------------------------------------------

def canonical_inputs_bytes(inputs: Any) -> bytes:
    """Canonical JSON bytes for the inputs object.

    Object keys are sorted ascending, no insignificant whitespace is emitted,
    and non-ASCII characters are written as UTF-8. This must stay identical to
    ``NotRunHarness.CanonicalJsonSha256`` on the C# side.
    """
    return json.dumps(inputs, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")


def compute_inputs_digest(inputs: Any) -> str:
    return "sha256:" + hashlib.sha256(canonical_inputs_bytes(inputs)).hexdigest()


# ---------------------------------------------------------------------------
# Validation
# ---------------------------------------------------------------------------

def _is_int(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def _nonempty_str(value: Any) -> bool:
    return isinstance(value, str) and value.strip() != ""


def load_result(path: str | Path) -> dict[str, Any]:
    with open(path, "r", encoding="utf-8") as handle:
        document = json.load(handle)
    if not isinstance(document, dict):
        raise GuardError(f"{path}: raw result root must be a JSON object")
    return document


def validate_result(document: Any, *, allow_synthetic: bool = False) -> dict[str, Any]:
    """Validate one raw-result envelope; raise GuardError listing all problems."""
    errors: list[str] = []

    def fail(message: str) -> None:
        errors.append(message)

    if not isinstance(document, dict):
        raise GuardError("raw result root must be a JSON object")

    if document.get("synthetic") is True and not allow_synthetic:
        fail("synthetic test fixture is not performance evidence and cannot be accepted")
    if "synthetic" in document and not isinstance(document["synthetic"], bool):
        fail("'synthetic' must be a boolean when present")

    required = (
        "schemaVersion", "suite", "caseId", "domain", "lane", "phase", "status",
        "inputs", "inputsDigest", "environment", "warmupOps", "measuredOps",
        "batchOps", "repetitions", "samples",
    )
    for key in required:
        if key not in document:
            fail(f"missing required property '{key}'")
    if errors:
        raise GuardError("; ".join(errors))

    if document["schemaVersion"] != SCHEMA_VERSION or not _is_int(document["schemaVersion"]):
        fail(f"schemaVersion must be {SCHEMA_VERSION}")
    if document["suite"] != SUITE:
        fail(f"suite must be '{SUITE}'")
    if not _nonempty_str(document["caseId"]):
        fail("caseId must be a non-empty string")
    if document["domain"] not in DOMAINS:
        fail(f"domain must be one of {DOMAINS}")
    if document["lane"] not in LANES:
        fail(f"lane must be one of {LANES}")
    if document["phase"] not in PHASES:
        fail(f"phase must be one of {PHASES}")
    status = document["status"]
    if status not in STATUSES:
        fail(f"status must be one of {STATUSES}")

    inputs = document["inputs"]
    if not isinstance(inputs, dict):
        fail("inputs must be an object")
    else:
        expected_digest = compute_inputs_digest(inputs)
        if document["inputsDigest"] != expected_digest:
            fail("inputsDigest does not match the canonical digest of inputs")

    environment = document["environment"]
    if not isinstance(environment, dict):
        fail("environment must be an object")
    else:
        for key in ("os", "arch", "runtime", "processorCount"):
            if key not in environment:
                fail(f"environment is missing '{key}'")

    for key in ("warmupOps", "measuredOps", "batchOps", "repetitions"):
        value = document[key]
        if not _is_int(value) or value < 0:
            fail(f"'{key}' must be a non-negative integer")
    if _is_int(document["measuredOps"]) and document["measuredOps"] <= 0:
        fail("'measuredOps' must be positive")
    if _is_int(document["batchOps"]) and document["batchOps"] <= 0:
        fail("'batchOps' must be positive")
    if _is_int(document["repetitions"]) and document["repetitions"] <= 0:
        fail("'repetitions' must be positive")

    samples = document["samples"]
    if not isinstance(samples, list):
        fail("'samples' must be an array")

    if "comparability" in document:
        comparability = document["comparability"]
        if not isinstance(comparability, dict) or not _nonempty_str(comparability.get("status")):
            fail("'comparability' must be an object with a non-empty 'status'")
        elif comparability.get("status") == "NOT COMPARABLE" and status == "MEASURED":
            fail("a NOT COMPARABLE result cannot be MEASURED")

    allocations_kind = document.get("allocationsKind")
    if allocations_kind is not None and allocations_kind not in ALLOCATION_KINDS:
        fail(f"'allocationsKind' must be one of {ALLOCATION_KINDS} when present")

    if status == "NOT RUN":
        if "notRunReason" not in document or not _nonempty_str(document.get("notRunReason")):
            fail("NOT RUN requires a non-empty 'notRunReason'")
        if isinstance(samples, list) and samples:
            fail("NOT RUN must have an empty 'samples' array; no number may be attached")
    elif status == "INVALID":
        if not _nonempty_str(document.get("invalidReason")):
            fail("INVALID requires a non-empty 'invalidReason'")
    elif status == "MEASURED":
        if document.get("notRunReason") not in (None, ""):
            fail("MEASURED must not carry a notRunReason")
        if allocations_kind not in ALLOCATION_KINDS:
            fail(f"MEASURED requires allocationsKind in {ALLOCATION_KINDS}")
        if document.get("sampleGranularity") != "per-batch":
            fail("MEASURED requires sampleGranularity == 'per-batch'")
        if document.get("phase") == "cold" and not _nonempty_str(document.get("coldContract")):
            fail("cold MEASURED results require a non-empty 'coldContract'")
        if isinstance(samples, list):
            if not samples:
                fail("MEASURED requires at least one sample")
            deterministic = (
                _is_int(document["repetitions"])
                and _is_int(document["measuredOps"])
                and _is_int(document["batchOps"])
                and document["batchOps"] > 0
            )
            if deterministic:
                batches_per_repetition = math.ceil(
                    document["measuredOps"] / document["batchOps"]
                )
                expected_samples = document["repetitions"] * batches_per_repetition
                if len(samples) != expected_samples:
                    fail(
                        "MEASURED requires len(samples) == repetitions * batchesPerRepetition "
                        f"({expected_samples}); got {len(samples)}"
                    )
                expected_ops = document["measuredOps"] * document["repetitions"]
                retained_ops = sum(
                    sample.get("ops", 0)
                    for sample in samples
                    if isinstance(sample, dict) and _is_int(sample.get("ops"))
                )
                if retained_ops != expected_ops:
                    fail(
                        "MEASURED requires sum(samples[].ops) == measuredOps * repetitions "
                        f"({expected_ops}); got {retained_ops}"
                    )
                for index, sample in enumerate(samples):
                    if isinstance(sample, dict) and _is_int(sample.get("ops")):
                        if sample["ops"] > document["batchOps"]:
                            fail(
                                f"samples[{index}].ops exceeds batchOps ({document['batchOps']})"
                            )
            for index, sample in enumerate(samples):
                if not isinstance(sample, dict):
                    fail(f"samples[{index}] must be an object")
                    continue
                ops = sample.get("ops")
                elapsed = sample.get("elapsedNs")
                allocated = sample.get("allocatedBytes")
                if not _is_int(ops) or ops <= 0:
                    fail(f"samples[{index}].ops must be a positive integer")
                if not _is_int(elapsed) or elapsed <= 0:
                    fail(f"samples[{index}].elapsedNs must be a positive integer")
                if not _is_int(allocated) or allocated < 0:
                    fail(f"samples[{index}].allocatedBytes must be a non-negative integer")

    if errors:
        raise GuardError("; ".join(errors))
    return document


# ---------------------------------------------------------------------------
# Metrics (MEASURED only)
# ---------------------------------------------------------------------------

def nearest_rank(sorted_values: list[float], percentile: int) -> float:
    """Nearest-rank percentile on a non-empty ascending list."""
    if not sorted_values:
        raise GuardError("nearest-rank requires at least one sample")
    if not 0 < percentile <= 100:
        raise GuardError("percentile must be in (0, 100]")
    rank = math.ceil(percentile / 100.0 * len(sorted_values))
    return sorted_values[rank - 1]


def _require_metrics_document(document: dict[str, Any], *, allow_synthetic: bool = False) -> None:
    validate_result(document, allow_synthetic=allow_synthetic)
    if document["status"] != "MEASURED":
        raise NotReportable(f"status is {document['status']}; no metrics may be computed")
    comparability = document.get("comparability")
    if isinstance(comparability, dict) and comparability.get("status") == "NOT COMPARABLE":
        raise NotReportable("pair is NOT COMPARABLE; no metrics may be computed")
    if document.get("synthetic") is True and not allow_synthetic:
        raise NotReportable("synthetic data is not performance evidence")


def compute_metrics(document: dict[str, Any], *, allow_synthetic: bool = False) -> dict[str, Any]:
    """Return derived metrics for one MEASURED envelope.

    Percentiles are nearest-rank over per-batch ns/op (each retained sample is one
    measured batch). Throughput is ``sum(ops) / sum(elapsedNs) * 1e9``. Samples are
    never trimmed.
    """
    _require_metrics_document(document, allow_synthetic=allow_synthetic)
    samples = document["samples"]
    ns_per_op = [sample["elapsedNs"] / sample["ops"] for sample in samples]
    ordered = sorted(ns_per_op)
    total_ops = sum(sample["ops"] for sample in samples)
    total_ns = sum(sample["elapsedNs"] for sample in samples)
    total_allocated = sum(sample["allocatedBytes"] for sample in samples)

    return {
        "caseId": document["caseId"],
        "domain": document["domain"],
        "lane": document["lane"],
        "phase": document["phase"],
        "status": "MEASURED",
        "sampleCount": len(samples),
        "percentileMethod": "nearest-rank",
        "latencyUnit": "ns/op over per-sample ns/op",
        "percentiles": {f"p{p}": round(nearest_rank(ordered, p), 6) for p in PERCENTILES},
        "throughputOpsPerSecond": round(total_ops / total_ns * 1e9, 3),
        "allocatedBytesPerOp": round(total_allocated / total_ops, 6),
        "allocationsKind": document["allocationsKind"],
        "inputsDigest": document["inputsDigest"],
        "synthetic": bool(document.get("synthetic", False)),
        "sampleCountGuard": "no trimming or winsorising; all retained samples counted",
    }


# ---------------------------------------------------------------------------
# Comparison (MEASURED only, strict pair guards)
# ---------------------------------------------------------------------------

def _environment_fingerprint(document: dict[str, Any]) -> dict[str, Any]:
    environment = document["environment"]
    return {key: environment.get(key) for key in ENVIRONMENT_FINGERPRINT_KEYS}


def compare_results(
    legacy_document: dict[str, Any],
    nextgen_document: dict[str, Any],
    *,
    threshold_pct: float | None = None,
    min_samples: int | None = None,
    allow_synthetic: bool = False,
) -> dict[str, Any]:
    """Compare a legacy baseline against a NextGen candidate.

    Raises GuardError/NotReportable when the pair is not a valid MEASURED pair.
    A regression/improvement verdict is only produced when both a threshold and
    a minimum sample count are stated; otherwise the result is descriptive.
    """
    _require_metrics_document(legacy_document, allow_synthetic=allow_synthetic)
    _require_metrics_document(nextgen_document, allow_synthetic=allow_synthetic)

    if legacy_document["lane"] != "legacy":
        raise GuardError("baseline must be the legacy lane")
    if nextgen_document["lane"] != "nextgen":
        raise GuardError("candidate must be the nextgen lane")

    pair_fields = (
        "suite", "caseId", "domain", "phase", "inputsDigest", "warmupOps",
        "measuredOps", "batchOps", "repetitions", "allocationsKind",
    )
    mismatches = [field for field in pair_fields if legacy_document[field] != nextgen_document[field]]
    if legacy_document["inputs"] != nextgen_document["inputs"]:
        mismatches.append("inputs")
    fingerprint_legacy = _environment_fingerprint(legacy_document)
    fingerprint_nextgen = _environment_fingerprint(nextgen_document)
    if fingerprint_legacy != fingerprint_nextgen:
        mismatches.append("environment")
    if mismatches:
        raise GuardError(
            "pair is not comparable; mismatched: " + ", ".join(mismatches)
        )

    if threshold_pct is not None and min_samples is not None:
        if threshold_pct < 0:
            raise GuardError("threshold-pct must be >= 0")
        if min_samples < 1:
            raise GuardError("min-samples must be >= 1")
    elif threshold_pct is not None or min_samples is not None:
        raise GuardError("a regression verdict requires both --threshold-pct and --min-samples")

    legacy_metrics = compute_metrics(legacy_document, allow_synthetic=allow_synthetic)
    nextgen_metrics = compute_metrics(nextgen_document, allow_synthetic=allow_synthetic)

    legacy_p50 = legacy_metrics["percentiles"]["p50"]
    nextgen_p50 = nextgen_metrics["percentiles"]["p50"]
    delta_pct = (nextgen_p50 - legacy_p50) / legacy_p50 * 100.0 if legacy_p50 else None

    verdict = "DESCRIPTIVE ONLY (no threshold/minimum samples stated)"
    if threshold_pct is not None and min_samples is not None:
        if len(legacy_document["samples"]) < min_samples or len(nextgen_document["samples"]) < min_samples:
            verdict = "INSUFFICIENT SAMPLES (minimum samples not met)"
        elif delta_pct is None:
            verdict = "INCONCLUSIVE (baseline p50 is zero)"
        elif delta_pct > threshold_pct:
            verdict = "REGRESSION (candidate p50 above baseline beyond threshold)"
        elif delta_pct < -threshold_pct:
            verdict = "IMPROVEMENT (candidate p50 below baseline beyond threshold)"
        else:
            verdict = "WITHIN THRESHOLD"

    return {
        "kind": "slforge-bench-comparison",
        "legacy": legacy_metrics,
        "nextgen": nextgen_metrics,
        "candidateMinusBaselineP50Percent": None if delta_pct is None else round(delta_pct, 3),
        "verdictBasis": "p50 ns/op; candidate = nextgen, baseline = legacy",
        "thresholdPct": threshold_pct,
        "minSamples": min_samples,
        "verdict": verdict,
        "guards": {
            "bothMeasured": True,
            "notSynthetic": not (legacy_document.get("synthetic") or nextgen_document.get("synthetic")),
            "inputsDigestEqual": True,
            "environmentFingerprintEqual": True,
            "noTrimming": True,
            "coldWarmSeparated": legacy_document["phase"] == nextgen_document["phase"],
        },
    }


# ---------------------------------------------------------------------------
# Manifest guard (static only; no numbers)
# ---------------------------------------------------------------------------

def check_manifests(root: str | Path) -> dict[str, Any]:
    """Statically check scenario manifests; every case must be NOT RUN."""
    root_path = Path(root)
    manifests = sorted(root_path.glob("*/scenarios.json"))
    errors: list[str] = []
    case_count = 0
    domains: list[str] = []

    def walk_for_measurement(value: Any, where: str) -> None:
        if isinstance(value, dict):
            if value.get("status") == "MEASURED":
                errors.append(f"{where}: manifest contains a MEASURED status")
            for key in ("elapsedNs", "throughputOpsPerSecond", "allocationBytesPerOp", "samples"):
                if key in value:
                    errors.append(f"{where}: manifest contains result field '{key}'")
            for key, item in value.items():
                walk_for_measurement(item, f"{where}.{key}")
        elif isinstance(value, list):
            for index, item in enumerate(value):
                walk_for_measurement(item, f"{where}[{index}]")

    for manifest_path in manifests:
        where = str(manifest_path)
        try:
            document = json.loads(manifest_path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as error:
            errors.append(f"{where}: unreadable JSON ({error})")
            continue
        if not isinstance(document, dict):
            errors.append(f"{where}: root must be an object")
            continue
        domain = document.get("domain")
        domains.append(str(domain))
        if document.get("schemaVersion") != SCHEMA_VERSION:
            errors.append(f"{where}: schemaVersion must be 1")
        if document.get("suite") != SUITE:
            errors.append(f"{where}: suite must be '{SUITE}'")
        if domain != manifest_path.parent.name:
            errors.append(f"{where}: domain '{domain}' does not match directory '{manifest_path.parent.name}'")
        if document.get("status") != "NOT RUN":
            errors.append(f"{where}: manifest status must be NOT RUN")
        if not _nonempty_str(document.get("notRunReason")):
            errors.append(f"{where}: missing notRunReason")
        comparability = document.get("comparability")
        if not isinstance(comparability, dict) or comparability.get("status") != "NOT COMPARABLE":
            errors.append(f"{where}: manifest comparability must be NOT COMPARABLE")
        sampling = document.get("sampling")
        if not isinstance(sampling, dict):
            errors.append(f"{where}: missing sampling")
        else:
            for key in ("coldWarmupOps", "warmWarmupOps", "measuredOps", "batchOps", "repetitions"):
                if not _is_int(sampling.get(key)):
                    errors.append(f"{where}: sampling.{key} must be an integer")
        cases = document.get("cases")
        if not isinstance(cases, list) or not cases:
            errors.append(f"{where}: cases must be a non-empty array")
            continue
        seen: set[str] = set()
        for index, case in enumerate(cases):
            case_count += 1
            label = f"{where}: cases[{index}]"
            if not isinstance(case, dict):
                errors.append(f"{label}: must be an object")
                continue
            case_id = case.get("caseId")
            if not _nonempty_str(case_id):
                errors.append(f"{label}: missing caseId")
            elif case_id in seen:
                errors.append(f"{label}: duplicate caseId '{case_id}'")
            else:
                seen.add(case_id)
            if case.get("status") != "NOT RUN":
                errors.append(f"{label}: case status must be NOT RUN")
            case_comparability = case.get("comparability")
            if not isinstance(case_comparability, dict) or case_comparability.get("status") != "NOT COMPARABLE":
                errors.append(f"{label}: case comparability must be NOT COMPARABLE")
            lanes = case.get("lanes")
            if not isinstance(lanes, dict):
                errors.append(f"{label}: missing lanes")
            else:
                for lane in LANES:
                    lane_info = lanes.get(lane)
                    if not isinstance(lane_info, dict):
                        errors.append(f"{label}: missing lane '{lane}'")
                    else:
                        for key in ("target", "source", "operation"):
                            if not _nonempty_str(lane_info.get(key)):
                                errors.append(f"{label}: lane '{lane}' missing '{key}'")
            if not isinstance(case.get("inputs"), dict):
                errors.append(f"{label}: missing inputs object")
            walk_for_measurement(case, label)
        walk_for_measurement(document, where)

    return {
        "manifestCount": len(manifests),
        "caseCount": case_count,
        "domains": sorted(domains),
        "measuredCases": 0,
        "errors": errors,
    }


# ---------------------------------------------------------------------------
# Rendering
# ---------------------------------------------------------------------------

def _metrics_markdown(metrics: dict[str, Any]) -> str:
    percentiles = metrics["percentiles"]
    return (
        f"| {metrics['lane']} | {metrics['phase']} | {metrics['sampleCount']} | "
        f"{percentiles['p50']:.3f} | {percentiles['p95']:.3f} | {percentiles['p99']:.3f} | "
        f"{metrics['throughputOpsPerSecond']:.3f} | {metrics['allocatedBytesPerOp']:.3f} |"
    )


def comparison_markdown(result: dict[str, Any]) -> str:
    legacy = result["legacy"]
    nextgen = result["nextgen"]
    lines = [
        "# SLForge benchmark comparison",
        "",
        f"Case: `{legacy['caseId']}` — phases `{legacy['phase']}` only.",
        "Baseline = legacy, candidate = nextgen. Both sides must be real MEASURED raw results.",
        "",
        "| Lane | Phase | Samples | p50 ns/op | p95 ns/op | p99 ns/op | ops/s | alloc bytes/op |",
        "| --- | --- | --- | --- | --- | --- | --- | --- |",
        _metrics_markdown(legacy),
        _metrics_markdown(nextgen),
        "",
        f"p50 change (candidate - baseline): **{result['candidateMinusBaselineP50Percent']}%**",
        f"Verdict: **{result['verdict']}**",
        "",
        "Guards: both MEASURED, not synthetic, identical inputs/digest, environment fingerprint, "
        "phase, sampling parameters; no trimming; cold and warm never merged.",
    ]
    return "\n".join(lines)


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------

def _read_json_argument(path: str) -> dict[str, Any]:
    try:
        return load_result(path)
    except (OSError, json.JSONDecodeError) as error:
        raise GuardError(f"{path}: cannot read JSON ({error})") from error


def command_validate(args: argparse.Namespace) -> int:
    failed = False
    for path in args.files:
        try:
            document = _read_json_argument(path)
            validate_result(document)
            print(f"VALID   {path}  status={document['status']}  case={document['caseId']}  lane={document['lane']}  phase={document['phase']}")
        except GuardError as error:
            failed = True
            print(f"INVALID {path}  {error}")
    return 1 if failed else 0


def command_summary(args: argparse.Namespace) -> int:
    document = _read_json_argument(args.file)
    try:
        validate_result(document)
    except GuardError as error:
        print(f"INVALID {args.file}  {error}", file=sys.stderr)
        return 1
    if document["status"] != "MEASURED":
        print(f"{document['status']}: {args.file} — no metrics are available for this result.")
        return 3
    try:
        metrics = compute_metrics(document)
    except GuardError as error:
        print(f"REFUSED {args.file}  {error}", file=sys.stderr)
        return 3

    if args.json:
        print(json.dumps(metrics, indent=2))
    else:
        percentiles = metrics["percentiles"]
        print(f"Case {metrics['caseId']} / {metrics['domain']} / {metrics['lane']} / {metrics['phase']}")
        print(f"Samples: {metrics['sampleCount']} ({metrics['percentileMethod']}, no trimming)")
        print(f"p50={percentiles['p50']:.3f} ns/op  p95={percentiles['p95']:.3f} ns/op  p99={percentiles['p99']:.3f} ns/op")
        print(f"Throughput: {metrics['throughputOpsPerSecond']:.3f} ops/s")
        print(f"Allocated: {metrics['allocatedBytesPerOp']:.3f} bytes/op ({metrics['allocationsKind']})")
    return 0


def command_compare(args: argparse.Namespace) -> int:
    legacy = _read_json_argument(args.legacy)
    nextgen = _read_json_argument(args.nextgen)
    try:
        result = compare_results(
            legacy,
            nextgen,
            threshold_pct=args.threshold_pct,
            min_samples=args.min_samples,
        )
    except NotReportable as error:
        print(f"REFUSED comparison: {error}", file=sys.stderr)
        return 3
    except GuardError as error:
        print(f"REFUSED comparison: {error}", file=sys.stderr)
        return 1

    if args.json:
        print(json.dumps(result, indent=2))
    elif args.markdown:
        print(comparison_markdown(result))
    else:
        print(comparison_markdown(result))
    return 0


def command_manifests(args: argparse.Namespace) -> int:
    report = check_manifests(args.root)
    if args.json:
        print(json.dumps(report, indent=2))
    else:
        print(
            f"Manifests: {report['manifestCount']}, cases: {report['caseCount']}, "
            f"MEASURED cases: {report['measuredCases']}, domains: {', '.join(report['domains'])}"
        )
        for error in report["errors"]:
            print(f"ERROR {error}")
    return 1 if report["errors"] else 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Validate SLForge benchmark raw results and compute guarded metrics.")
    subparsers = parser.add_subparsers(dest="command", required=True)

    validate_parser = subparsers.add_parser("validate", help="Validate raw-result envelopes.")
    validate_parser.add_argument("files", nargs="+")
    validate_parser.set_defaults(func=command_validate)

    summary_parser = subparsers.add_parser("summary", help="Compute metrics for one MEASURED result.")
    summary_parser.add_argument("file")
    summary_parser.add_argument("--json", action="store_true")
    summary_parser.set_defaults(func=command_summary)

    compare_parser = subparsers.add_parser("compare", help="Compare legacy and nextgen MEASURED results.")
    compare_parser.add_argument("--legacy", required=True)
    compare_parser.add_argument("--nextgen", required=True)
    compare_parser.add_argument("--threshold-pct", type=float, default=None)
    compare_parser.add_argument("--min-samples", type=int, default=None)
    compare_parser.add_argument("--json", action="store_true")
    compare_parser.add_argument("--markdown", action="store_true")
    compare_parser.set_defaults(func=command_compare)

    manifests_parser = subparsers.add_parser("manifests", help="Statically check scenario manifests.")
    manifests_parser.add_argument(
        "--root",
        default=str(Path(__file__).resolve().parents[1]),
        help="benchmarks directory containing <domain>/scenarios.json",
    )
    manifests_parser.add_argument("--json", action="store_true")
    manifests_parser.set_defaults(func=command_manifests)

    return parser


def main(argv: Iterable[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(list(argv) if argv is not None else None)
    try:
        return int(args.func(args))
    except GuardError as error:
        print(f"ERROR {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
