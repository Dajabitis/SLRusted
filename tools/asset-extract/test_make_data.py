"""python -I tools/asset-extract/test_make_data.py"""

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import batch_extract  # noqa: E402
import make_data  # noqa: E402


def write(root: Path, text: str) -> None:
    for name in ["schema/schema.json", *(f"world/{name}.json" for name in make_data.WORLD)]:
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text)


class MakeData(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)

    def test_supports_the_build_the_extractors_were_checked_with(self):
        self.assertEqual(make_data.BUILD, batch_extract.BUILD)
        self.assertTrue(batch_extract.VERSION.startswith(make_data.VERSION))

    def test_refuses_another_build(self):
        manifest = self.root / "steamapps" / "appmanifest_996560.acf"
        manifest.parent.mkdir()
        manifest.write_text('"AppState"\n{\n\t"buildid"\t\t"27538156"\n}\n')
        self.assertEqual(make_data.installed_build(self.root), 27538156)
        with self.assertRaises(SystemExit):
            make_data.check_build(27538156)
        with self.assertRaises(SystemExit):
            make_data.check_build(make_data.installed_build(self.root / "nothing"))
        make_data.check_build(make_data.BUILD)

    @unittest.skipUnless(sys.platform == "linux", "needs SIGKILL")
    def test_says_when_the_memory_ran_out(self):
        command = [sys.executable, "-c", "import os; os.kill(os.getpid(), 9)"]
        self.assertIn("too little memory", self.logged(command, fails=True))

    def logged(self, command, fails=False):
        with contextlib.redirect_stdout(io.StringIO()) as output:
            with self.assertRaises(SystemExit) if fails else contextlib.nullcontext():
                make_data.Progress({}).run("Reading", command)
        return output.getvalue()

    def test_logs_finished_files_and_hides_the_rest(self):
        script = "print('roles.json         45 human roles'); print('Error generating tree nodes:')"
        output = self.logged([sys.executable, "-c", script])
        self.assertIn("1/14 roles.json", output)
        self.assertNotIn("tree nodes", output)
        self.assertIn("tree nodes", self.logged([sys.executable, "-c", script + "; exit(3)"], fails=True))

    def test_finds_missing_and_cut_files(self):
        write(self.root, "{}")
        self.assertEqual(make_data.missing(self.root), [])
        (self.root / "world/items.json").write_text('{"a": ')
        (self.root / "world/roles.json").unlink()
        self.assertEqual(make_data.missing(self.root), ["world/items.json", "world/roles.json"])

    def test_notes_the_version(self):
        write(self.root, "{}")
        make_data.note_version(self.root)
        noted = json.loads((self.root / "world/version.json").read_text())
        self.assertEqual(noted, {"build": make_data.BUILD, "data": make_data.DATA})

    def test_replaces_the_data_and_keeps_the_cache(self):
        data, new = self.root / "data", self.root / "data.new"
        write(data, "1")
        write(new, "2")
        (data / "cache").mkdir()
        (data / "cache/key.json").write_text("key")
        make_data.replace(new, data)
        self.assertEqual((data / "world/items.json").read_text(), "2")
        self.assertEqual((data / "cache/key.json").read_text(), "key")
        self.assertEqual(sorted(p.name for p in data.iterdir()), ["cache", "schema", "world"])
        self.assertFalse(new.exists())


if __name__ == "__main__":
    unittest.main()
