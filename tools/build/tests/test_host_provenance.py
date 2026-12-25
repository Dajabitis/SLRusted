"""Compiler-side Host provenance controls. No compiler, server, or network."""
from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import slforge_build as build


class HostProvenanceTests(unittest.TestCase):
    def test_clean_graph_maps_only_the_checkout_and_keeps_framework_dependent_publish(self):
        for rid in ("linux-x64", "win-x64"):
            for name in ("checkout A1", "checkout A2"):
                root = (Path.cwd() / name).resolve()
                env = {"FIXTURE": "unchanged"}
                with self.subTest(rid=rid, name=name), patch.object(build, "REPO", root), patch.object(build, "run") as run:
                    build.publish_host(Path("stage"), rid, env, clean=True)
                    args = run.call_args.args[0]
                    self.assertEqual([x for x in args if x.startswith("-p:PathMap=")],
                                     [f"-p:PathMap={root}{os.sep}=/_/src/"])
                    self.assertIn("-p:Deterministic=true", args)
                    self.assertEqual(args[args.index("-r") + 1], rid)
                    self.assertEqual(args[args.index("--self-contained") + 1], "false")
                    self.assertEqual(args[args.index("-o") + 1], str(Path("stage/host")))
                    self.assertIs(run.call_args.kwargs["env"], env)

    def test_dirty_local_publish_keeps_debug_paths_and_existing_environment(self):
        with patch.object(build, "run") as run:
            build.publish_host(Path("stage"), "linux-x64", {"PathMap": "local=debug"}, clean=False)
            self.assertFalse(any(x.startswith(("-p:PathMap=", "-p:Deterministic="))
                                 for x in run.call_args.args[0]))

    def test_ambiguous_path_maps_fail_before_compilation(self):
        for name, env in (("x", {"pAtHmAp": "a=b"}), ("x;y", {}), ("x,y", {}),
                          ("x=y", {}), ("x%2cy", {}), ("x$(Foo)", {})):
            with self.subTest(name=name, env=env), patch.object(build, "REPO", Path.cwd() / name), patch.object(build, "run") as run:
                with self.assertRaisesRegex(build.BuildError, "PathMap"):
                    build.publish_host(Path("stage"), "linux-x64", env, clean=True)
                run.assert_not_called()

    def test_changed_host_bytes_still_change_raw_runtime_manifest(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            manifests = []
            for name, content in (("A1", b"host-one"), ("A2", b"host-two")):
                stage = root / name
                (stage / "host").mkdir(parents=True)
                (stage / "host/Game.dll").write_bytes(content)
                build.write_manifest(stage, "linux-x64", "1.0", "a" * 40, {}, {}, "8.0.428")
                raw = (stage / "manifest.json").read_bytes()
                entry, = json.loads(raw)["files"]
                self.assertEqual(entry["sha256"], hashlib.sha256(content).hexdigest())
                manifests.append(hashlib.sha256(raw).digest())
            self.assertNotEqual(*manifests)


if __name__ == "__main__":
    unittest.main()
