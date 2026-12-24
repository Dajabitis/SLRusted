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

    def test_portable_analyzer_copies_only_direct_dll_and_attests_pdb(self) -> None:
        for mismatch in (False, True):
            with self.subTest(mismatch=mismatch), tempfile.TemporaryDirectory() as tmp:
                staging = Path(tmp)
                sdk_dir = staging / "sdk"
                (sdk_dir / "analyzers").mkdir(parents=True)
                def snapshot(repo, source, commit):
                    # No managed compiler invoked by this fixture.
                    project = source / slforge_build.PORTABLE_ANALYZER_PROJECT
                    parent = project.parent
                    for role in ("obj", "bin"):
                        directory = parent / role / "Release" / "netstandard2.0"
                        directory.mkdir(parents=True)
                        for ext in ("dll", "pdb"):
                            data = b"wrong" if mismatch and role == "obj" and ext == "pdb" else ext.encode()
                            (directory / ("SLForge.Analyzers." + ext)).write_bytes(data)
                    project.write_text("fixture", encoding="utf-8")
                    return source
                with patch.object(slforge_build, "canonical_snapshot", side_effect=snapshot), patch.object(
                    slforge_build, "portable_arguments", return_value=["-p:SLForgePortableBuild=true"]
                ), patch.object(slforge_build, "portable_receipt", return_value={"policy": "fixture"}), patch.object(
                    slforge_build, "run", return_value=""
                ) as run:
                    if mismatch:
                        with self.assertRaisesRegex(slforge_build.BuildError, "obj/bin output mismatch"):
                            slforge_build.build_portable_analyzer(staging, sdk_dir, "fixture", {})
                    else:
                        receipt = slforge_build.build_portable_analyzer(staging, sdk_dir, "fixture", {})
                        self.assertEqual(sorted(p.name for p in (sdk_dir / "analyzers").iterdir()), ["SLForge.Analyzers.dll"])
                        self.assertEqual((sdk_dir / "analyzers" / "SLForge.Analyzers.dll").read_bytes(), b"dll")
                        self.assertTrue(receipt["artifacts"]["SLForge.Analyzers.dll"]["staged"])
                        self.assertFalse(receipt["artifacts"]["SLForge.Analyzers.pdb"]["staged"])
                    self.assertIn("-p:SLForgePortableBuild=true", run.call_args.args[0])
                    self.assertEqual(run.call_args.kwargs["env"]["DOTNET_CLI_UI_LANGUAGE"], "en-US")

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
