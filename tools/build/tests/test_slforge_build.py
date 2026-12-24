"""Synthetic controls for managed SDK resolution and build receipts."""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import slforge_build  # noqa: E402


class ManagedSdkResolutionTests(unittest.TestCase):
    def test_dotnet_commands_use_pinned_sdk_working_directory(self) -> None:
        self.assertTrue((slforge_build.DOTNET_WORKDIR / "global.json").is_file())
        for args, capture in (
            (["dotnet", "--version"], True),
            (["dotnet", "build", str(slforge_build.SDK_PROJECT)], False),
            (["dotnet", "build", str(slforge_build.ANALYZER_PROJECT)], False),
            (["dotnet", "publish", str(slforge_build.HOST_PROJECT)], False),
            (["dotnet", "publish", str(slforge_build.GENERATED_DIR / "Generated.csproj")], False),
        ):
            with self.subTest(args=args), patch.object(slforge_build.subprocess, "run") as run:
                run.return_value = subprocess.CompletedProcess(args, 0, stdout="8.0.428\n")
                env = {"PATH": "test"}
                slforge_build.run(args, env=env, capture=capture)
                self.assertEqual(run.call_args.args[0], args)
                self.assertEqual(run.call_args.kwargs["cwd"], slforge_build.DOTNET_WORKDIR)
                self.assertEqual(run.call_args.kwargs["env"], env)

    def test_rust_and_generator_commands_keep_repo_working_directory(self) -> None:
        for args in (["cargo", "build"], [sys.executable, "generator.py"]):
            with self.subTest(args=args), patch.object(slforge_build.subprocess, "run") as run:
                run.return_value = subprocess.CompletedProcess(args, 0)
                slforge_build.run(args, env={})
                self.assertEqual(run.call_args.kwargs["cwd"], slforge_build.REPO)

    def test_counter_exporter_inherits_pinned_managed_sdk_context(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            generated = base / "generated"
            exporter = base / "slforge-export"

            def emit(args, **kwargs):
                project = generated / "SLForge.Counter" / "Generated.csproj"
                dll = project.parent / "bin" / "Release" / "net8.0" / "SLForge.Counter.dll"
                dll.parent.mkdir(parents=True)
                project.write_text("test", encoding="utf-8")
                dll.write_bytes(b"test")
                return ""

            with patch.object(slforge_build, "GENERATED_DIR", generated), patch.object(
                slforge_build, "export_binary", return_value=exporter
            ), patch.object(slforge_build, "run", side_effect=emit) as run:
                slforge_build.generate_sdk({})
                run.assert_called_once_with(
                    [str(exporter), str(generated), str(slforge_build.SDK_PROJECT)],
                    env={}, cwd=slforge_build.DOTNET_WORKDIR,
                )

    def test_sdk_version_readback_requires_expected_stable_major(self) -> None:
        with patch.object(slforge_build, "run", return_value="8.0.428\n") as run:
            self.assertEqual(slforge_build.managed_sdk_version({}, 8), "8.0.428")
            run.assert_called_once_with(["dotnet", "--version"], env={}, capture=True)
        for invalid in ("10.0.405", "8.0.419", "8.0.429", "8.0.428-preview", "8.1.1", "", "warning\n8.0.428"):
            with self.subTest(invalid=invalid), patch.object(slforge_build, "run", return_value=invalid):
                with self.assertRaises(slforge_build.BuildError):
                    slforge_build.managed_sdk_version({}, 8)

    def test_manifest_records_observed_sdk_and_existing_payload_fields(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            staging = Path(tmp)
            payload = staging / "witness.bin"
            payload.write_bytes(b"test")
            slforge_build.write_manifest(staging, "win-x64", "test-version", "test-commit",
                                         {"fingerprint": "test"}, {"mode": "test"}, "8.0.428")
            manifest = json.loads((staging / "manifest.json").read_text(encoding="utf-8"))
            self.assertEqual(manifest["dotnet_sdk"], "8.0.428")
            self.assertEqual(manifest["git_commit"], "test-commit")
            self.assertEqual(manifest["abi"], {"fingerprint": "test"})
            self.assertEqual(manifest["runtime"], {"mode": "test"})
            self.assertEqual(manifest["files"], [{"path": "witness.bin", "size": 4,
                                                    "sha256": slforge_build.sha256(payload)}])


if __name__ == "__main__":
    unittest.main()
