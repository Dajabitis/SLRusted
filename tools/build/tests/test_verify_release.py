"""Synthetic verification of toolkit provenance and cross-kit source lineage."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import package_slforge  # noqa: E402
import verify_release  # noqa: E402

VERSION = "1.0.0"
COMMIT = "test-head"
DIGESTS = {"win-x64": "a" * 64, "linux-x64": "b" * 64}


def sdk_receipt(rid: str) -> dict:
    return {"manifest_sha256": DIGESTS[rid], "target": rid,
            "git_commit": COMMIT, "product_version": VERSION}


def toolkit_sidecar(kind: str) -> dict:
    return {"target": "win-x64", "targets": list(DIGESTS),
            "source_build": {rid: sdk_receipt(rid) if kind == "sdk"
                             else {"status": "BUILT_CURRENT_SOURCE"} for rid in DIGESTS}}


class ToolkitProvenanceTests(unittest.TestCase):
    def kit(self, kind: str, sidecar: dict | None = None) -> dict:
        label = "SLForge-SDK" if kind == "sdk" else "SLForge-DeveloperTools"
        return {"name": f"{label}-v{VERSION}.zip", "kind": kind,
                **verify_release.toolkit_provenance(
                    toolkit_sidecar(kind) if sidecar is None else sidecar, kind, VERSION, COMMIT)}

    def server(self, os_name: str) -> dict:
        rid = verify_release.RIDS[os_name]
        suffix = ".zip" if os_name == "windows" else ".tar.gz"
        return {"name": f"SLRusted-v{VERSION}-{os_name}-x86_64{suffix}", "kind": "server",
                "rid": rid, "source_build_manifest_sha256": DIGESTS[rid]}

    def combined(self, *kits: dict) -> dict:
        return verify_release.combined_manifest(VERSION, COMMIT, list(kits))

    def full(self, sdk: dict | None = None, tools: dict | None = None) -> dict:
        return self.combined(self.server("windows"), self.server("linux"),
                             self.kit("sdk", sdk), self.kit("devtools", tools))

    def test_exact_receipts_match_both_servers(self) -> None:
        result = self.full()
        self.assertEqual(result["kit_set_status"], "COMPLETE_STRUCTURAL")
        self.assertEqual(result["provenance_status"], "MATCHED")
        self.assertEqual(result["matched_sdk_server_rids"], ["linux-x64", "win-x64"])
        self.assertEqual(result["provenance_blockers"], [])

    def test_partial_structural_set_does_not_claim_complete_provenance(self) -> None:
        result = self.combined(self.server("windows"), self.kit("sdk"), self.kit("devtools"))
        self.assertEqual(result["kit_set_status"], "INCOMPLETE")
        self.assertEqual(result["provenance_status"], "INCOMPLETE")
        self.assertEqual(result["matched_sdk_server_rids"], ["win-x64"])

    def test_missing_receipts_block_despite_complete_structure(self) -> None:
        sidecar = toolkit_sidecar("sdk")
        sidecar.pop("source_build")
        result = self.full(sdk=sidecar)
        self.assertEqual(result["kit_set_status"], "COMPLETE_STRUCTURAL")
        self.assertEqual(result["provenance_status"], "BLOCKED")
        self.assertIn("sdk/linux-x64: missing source receipt", result["provenance_blockers"])

    def test_sdk_digest_mismatch_and_identity_mismatch_block(self) -> None:
        for field, value in (("manifest_sha256", "not-a-hash"), ("target", "win-x64"),
                             ("git_commit", "stale"), ("product_version", "other")):
            with self.subTest(field=field):
                sidecar = toolkit_sidecar("sdk")
                sidecar["source_build"]["linux-x64"][field] = value
                self.assertEqual(self.full(sdk=sidecar)["provenance_status"], "BLOCKED")
        sidecar = toolkit_sidecar("sdk")
        sidecar["source_build"]["linux-x64"]["manifest_sha256"] = "c" * 64
        result = self.full(sdk=sidecar)
        self.assertEqual(result["provenance_status"], "BLOCKED")
        self.assertIn("sdk/linux-x64: source manifest digest differs from server", result["provenance_blockers"])

    def test_present_server_needs_matching_platform_receipts(self) -> None:
        sidecar = toolkit_sidecar("sdk")
        sidecar["targets"] = ["win-x64"]
        del sidecar["source_build"]["linux-x64"]
        result = self.full(sdk=sidecar)
        self.assertEqual(result["provenance_status"], "BLOCKED")
        self.assertIn("sdk/linux-x64: no verified receipt for present server", result["provenance_blockers"])

    def test_invalid_target_inventory_and_undeclared_map_entries_block(self) -> None:
        for targets in ([], ["win-x64", "win-x64"], ["win-x64", 1], ["linux-x64"]):
            with self.subTest(targets=targets):
                sidecar = toolkit_sidecar("sdk")
                sidecar["targets"] = targets
                self.assertEqual(self.full(sdk=sidecar)["provenance_status"], "BLOCKED")
        sidecar = toolkit_sidecar("sdk")
        sidecar["source_build"]["unknown"] = sdk_receipt("win-x64")
        self.assertEqual(self.full(sdk=sidecar)["provenance_status"], "BLOCKED")

    def test_prebuilt_tool_hold_propagates_to_combined(self) -> None:
        sidecar = toolkit_sidecar("devtools")
        sidecar["source_build"]["linux-x64"] = {"status": "HOLD", "reason": "no receipt"}
        result = self.full(tools=sidecar)
        self.assertEqual(result["provenance_status"], "BLOCKED")
        self.assertIn("devtools/linux-x64: tool build provenance HOLD", result["provenance_blockers"])

    def test_structural_sdk_archive_can_be_verified_but_provenance_blocked(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            label = f"SLForge-SDK-v{VERSION}"
            stage = root / label
            stage.mkdir()
            for relative in ("SLForge.SDK.dll", "SLForge.SDK.xml", "SLForge.Counter.dll",
                             "analyzers/SLForge.Analyzers.dll"):
                path = stage / "csharp" / relative
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b"synthetic")
            epoch = 1700000000
            package_slforge.finalize_manifest(stage, "sdk", "sdk-manifest.json",
                                              VERSION, COMMIT, False, epoch)
            archive = root / f"{label}.zip"
            package_slforge.write_archive(stage, archive, epoch)
            sidecar = {"name": archive.name, "sha256": package_slforge.sha256_file(archive),
                       "size": archive.stat().st_size, "version": VERSION, "product_version": VERSION,
                       "git_commit": COMMIT, "kit": "sdk", "sdk_contract_version": "2.0.0",
                       "sdk_api_version": 2, **toolkit_sidecar("sdk")}
            verified = verify_release.verify_sdk_kit(archive, sidecar, VERSION, COMMIT, "sdk", root / "verified")
            self.assertEqual(verified["source_build"]["win-x64"]["manifest_sha256"], DIGESTS["win-x64"])
            sidecar.pop("source_build")
            blocked = verify_release.verify_sdk_kit(archive, sidecar, VERSION, COMMIT, "sdk", root / "blocked")
            self.assertEqual(blocked["name"], verified["name"])
            self.assertTrue(blocked["provenance_blockers"])

            path = root / f"{label}.json"
            path.write_text(json.dumps(sidecar), encoding="utf-8")
            argv = ["verify_release.py", "--dist", str(root), "--version", VERSION, "--commit", COMMIT]
            with patch.object(sys, "argv", argv), self.assertRaisesRegex(SystemExit, "provenance blocked"):
                verify_release.main()
            report = json.loads((root / "release-manifest.json").read_text(encoding="utf-8"))
            self.assertEqual(report["kit_set_status"], "INCOMPLETE")
            self.assertEqual(report["provenance_status"], "BLOCKED")
            self.assertTrue(report["provenance_blockers"])

            sidecar.update(toolkit_sidecar("sdk"))
            path.write_text(json.dumps(sidecar), encoding="utf-8")
            with patch.object(sys, "argv", argv):
                verify_release.main()
            report = json.loads((root / "release-manifest.json").read_text(encoding="utf-8"))
            self.assertEqual(report["provenance_status"], "INCOMPLETE")
            self.assertEqual(report["provenance_blockers"], [])


if __name__ == "__main__":
    unittest.main()
