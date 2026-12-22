"""Validate classification coverage of supplied passive inventories, not test results.

Input JSON objects share schema_version=1, commit (40 hex), toolchain (exact
rustc identity), scope (same inventory scope). Windows and Linux inventory:
platform, listing_exit=0, inventory_sha256, target_resolution="complete",
doctest_coverage="complete" or "none_verified", doctest_evidence (reference),
unresolved=[], normalizer, rows. Normalizer contains producer_sha256,
raw_receipt_sha256 and review_evidence. Receipt pins both the original listing
and the normalization provenance; normalization is performed elsewhere.
Each row has package, package_manifest (repository-relative Cargo.toml),
target_kind (exact sorted Cargo kind array), target, observed_kind (unit,
integration, doc), name, ignored (bool), ignore_evidence (source reference).
Document test rows also require doc_evidence (source reference). Normalize
document test name path
separators only, from backslash to slash. Other names must remain exact.

Reviewed manifest: same shared fields, inventory_sha256 mapping platform to
raw inventory hash, normalized_sha256 mapping platform to exact normalized
JSON file bytes, normalizers mapping platform to independently reviewed
normalizer provenance, rows with the same compound key,
classification ("synthetic" or "trusted_fixture"), source_sha256 (canonical
source hash), review_evidence (nonempty independent review reference), platforms.
Each platform has availability, availability_evidence, full, core, ignored.
Present: ignored bool; full="required" or "explicit_ignored" as appropriate;
core="required" only for nonignored synthetic, otherwise "not_selected".
Absent: availability="cfg_absent", ignored=null, both gates="not_applicable_cfg";
availability_evidence must identify reviewed cfg/target absence evidence.

Normalizer must resolve targets/ignores/doctests/cfg against source and retain
raw evidence. A plain --list output alone cannot establish that. This validator
does not authenticate the manifest or its review evidence. The manifest must
be obtained independently from the review chain, not derived from untrusted
inputs at validation time. CLI reads/hashes normalized files once and checks
those exact bytes against manifest pins. It does not discover tests, emit
selectors, execute tests or certify exhaustive scope beyond supplied evidence.
"""
import argparse
import hashlib
from collections import Counter
import json
from pathlib import Path
import re
import sys

PLATFORMS = ("windows", "linux")
KEY_FIELDS = ("package", "package_manifest", "target_kind", "target", "observed_kind", "name")
KINDS = {"lib", "bin", "test", "example", "bench", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"}
OBSERVED_KINDS = {"unit", "integration", "doc"}
CLASSIFICATIONS = {"synthetic", "trusted_fixture"}


def strict_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate JSON object key")
        result[key] = value
    return result


def read_json(path):
    return read_bound_json(path)[0]


def read_bound_json(path):
    raw = Path(path).read_bytes()
    return json.loads(raw.decode("utf-8-sig"), object_pairs_hook=strict_object), hashlib.sha256(raw).hexdigest()


def valid_normalizer(value):
    return (isinstance(value, dict) and digest(value.get("producer_sha256"), 64) and
            digest(value.get("raw_receipt_sha256"), 64) and nonempty(value.get("review_evidence")))


def nonempty(value):
    return isinstance(value, str) and bool(value.strip()) and value == value.strip()


def digest(value, digits):
    return isinstance(value, str) and re.fullmatch(r"[a-fA-F0-9]{%d}" % digits, value) is not None


def compound_key(row):
    if not isinstance(row, dict) or not all(nonempty(row.get(k)) for k in KEY_FIELDS if k != "target_kind"):
        return None
    kinds = row.get("target_kind")
    if (not isinstance(kinds, list) or not kinds or
            not all(isinstance(k, str) and k in KINDS for k in kinds) or
            kinds != sorted(set(kinds))):
        return None
    package_manifest = row["package_manifest"]
    parts = package_manifest.split("/")
    if ("\\" in package_manifest or ":" in package_manifest or
            parts[-1] != "Cargo.toml" or any(p in {"", ".", ".."} for p in parts) or
            row["observed_kind"] not in OBSERVED_KINDS or
            (row["observed_kind"] == "doc" and "\\" in row["name"])):
        return None
    return tuple(tuple(kinds) if k == "target_kind" else row[k] for k in KEY_FIELDS)


def validate(windows, linux, manifest, normalized_hashes):
    errors = Counter()
    counts = Counter()

    def index(rows, label):
        result = {}
        package_names = {}
        if not isinstance(rows, list) or not rows:
            errors[label + "_rows_missing"] += 1
            return result
        for row in rows:
            key = compound_key(row)
            if key is None:
                errors[label + "_invalid_key"] += 1
                continue
            if package_names.setdefault(key[1], key[0]) != key[0]:
                errors[label + "_ambiguous_package"] += 1
            if key in result:
                errors[label + "_duplicate"] += 1
                continue
            result[key] = row
        return result

    inputs = {"windows": windows, "linux": linux, "manifest": manifest}
    for label, obj in inputs.items():
        if not isinstance(obj, dict):
            errors[label + "_invalid_document"] += 1
    if errors:
        return report(errors, counts)
    identity = tuple(manifest.get(k) for k in ("commit", "toolchain", "scope"))
    if not digest(identity[0], 40) or not all(nonempty(v) for v in identity[1:]):
        errors["invalid_identity"] += 1
    for label, obj in inputs.items():
        if type(obj.get("schema_version")) is not int or obj["schema_version"] != 1:
            errors[label + "_schema_version"] += 1
        if tuple(obj.get(k) for k in ("commit", "toolchain", "scope")) != identity:
            errors[label + "_identity_mismatch"] += 1

    manifest_hashes = manifest.get("inventory_sha256")
    if not isinstance(manifest_hashes, dict) or set(manifest_hashes) != set(PLATFORMS):
        errors["manifest_inventory_hashes_missing"] += 1
        manifest_hashes = {}
    normalized_pins = manifest.get("normalized_sha256")
    if not isinstance(normalized_pins, dict) or set(normalized_pins) != set(PLATFORMS):
        errors["manifest_normalized_hashes_missing"] += 1
        normalized_pins = {}
    manifest_normalizers = manifest.get("normalizers")
    if not isinstance(manifest_normalizers, dict) or set(manifest_normalizers) != set(PLATFORMS):
        errors["manifest_normalizers_missing"] += 1
        manifest_normalizers = {}
    if not isinstance(normalized_hashes, dict) or set(normalized_hashes) != set(PLATFORMS):
        errors["actual_normalized_hashes_missing"] += 1
        normalized_hashes = {}
    inventories = {}
    for platform, obj in (("windows", windows), ("linux", linux)):
        if obj.get("platform") != platform:
            errors[platform + "_platform_mismatch"] += 1
        if type(obj.get("listing_exit")) is not int or obj["listing_exit"] != 0:
            errors[platform + "_listing_not_successful"] += 1
        if not digest(obj.get("inventory_sha256"), 64):
            errors[platform + "_inventory_hash_missing"] += 1
        if obj.get("inventory_sha256") != manifest_hashes.get(platform):
            errors[platform + "_inventory_hash_mismatch"] += 1
        if (not digest(normalized_pins.get(platform), 64) or
                normalized_pins.get(platform) != normalized_hashes.get(platform)):
            errors[platform + "_normalized_hash_mismatch"] += 1
        if (not valid_normalizer(obj.get("normalizer")) or
                obj.get("normalizer") != manifest_normalizers.get(platform)):
            errors[platform + "_normalizer_provenance_mismatch"] += 1
        if obj.get("target_resolution") != "complete" or obj.get("unresolved") != []:
            errors[platform + "_unresolved_inventory"] += 1
        if (obj.get("doctest_coverage") not in ("complete", "none_verified") or
                not nonempty(obj.get("doctest_evidence"))):
            errors[platform + "_doctest_coverage_unknown"] += 1
        rows = index(obj.get("rows"), platform)
        if obj.get("doctest_coverage") == "none_verified" and any(k[4] == "doc" for k in rows):
            errors[platform + "_doctest_claim_conflict"] += 1
        for row in rows.values():
            if type(row.get("ignored")) is not bool or not nonempty(row.get("ignore_evidence")):
                errors[platform + "_ignore_unknown"] += 1
            if row["observed_kind"] == "doc" and not nonempty(row.get("doc_evidence")):
                errors[platform + "_doc_source_evidence_missing"] += 1
        inventories[platform] = rows
        counts[platform + "_inventory_rows"] = len(rows)

    reviewed = index(manifest.get("rows"), "manifest")
    union = set(inventories["windows"]) | set(inventories["linux"])
    counts["union_rows"] = len(union)
    counts["reviewed_rows"] = len(reviewed)
    errors["unclassified_rows"] += len(union - set(reviewed))
    errors["absent_on_both_rows"] += len(set(reviewed) - union)

    for key, row in reviewed.items():
        classification = row.get("classification")
        if not isinstance(classification, str) or classification not in CLASSIFICATIONS:
            errors["unknown_classification"] += 1
        if not digest(row.get("source_sha256"), 64) or not nonempty(row.get("review_evidence")):
            errors["missing_review_evidence"] += 1
        platforms = row.get("platforms")
        if not isinstance(platforms, dict) or set(platforms) != set(PLATFORMS):
            errors["platform_disposition_missing"] += 1
            continue
        for platform in PLATFORMS:
            disposition = platforms[platform]
            present = key in inventories[platform]
            if not isinstance(disposition, dict) or not nonempty(disposition.get("availability_evidence")):
                errors[platform + "_availability_evidence_missing"] += 1
                continue
            if not present:
                expected = ("cfg_absent", None, "not_applicable_cfg", "not_applicable_cfg")
            else:
                ignored = inventories[platform][key].get("ignored")
                expected = (
                    "present", ignored,
                    "explicit_ignored" if ignored is True else "required",
                    "required" if classification == "synthetic" and ignored is False else "not_selected",
                )
            actual = tuple(disposition.get(k) for k in ("availability", "ignored", "full", "core"))
            # bool and int compare equal in Python; require exact Boolean/null.
            expected_ignore_type = type(expected[1])
            if (actual != expected or type(actual[1]) is not expected_ignore_type or
                    (not present and "ignored" not in disposition)):
                errors[platform + "_disposition_conflict"] += 1
                continue
            counts[platform + "_" + expected[2]] += 1
            if expected[3] == "required":
                counts[platform + "_core_required"] += 1
    return report(errors, counts)


def report(errors, counts):
    problems = {key: value for key, value in sorted(errors.items()) if value}
    return {
        "classification_coverage": "BLOCKED" if problems else "COMPLETE_FOR_SUPPLIED_SCOPE",
        "counts": dict(sorted(counts.items())),
        "errors": problems,
        "test_execution": "NOT_PERFORMED",
        "release_gate": "NOT_EVALUATED",
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("windows", type=Path)
    parser.add_argument("linux", type=Path)
    parser.add_argument("manifest", type=Path)
    args = parser.parse_args()
    try:
        windows, wh = read_bound_json(args.windows)
        linux, lh = read_bound_json(args.linux)
        manifest = read_json(args.manifest)
        result = validate(windows, linux, manifest, {"windows": wh, "linux": lh})
    except (ValueError, OSError, TypeError):
        # No raw input values or test names in reports, including parse errors.
        result = report(Counter({"invalid_input": 1}), Counter())
    print(json.dumps(result, indent=2, sort_keys=True))
    return int(bool(result["errors"]))


if __name__ == "__main__":
    sys.exit(main())
