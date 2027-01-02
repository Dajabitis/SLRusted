"""What the installer does with a `data` folder: python -I tools/egg/test_install.py

Making data needs Steam. Here it only starts, and stops at a stand-in for Python.
"""

import re
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
MAKE_DATA = (HERE.parent / "asset-extract/make_data.py").read_text(encoding="utf-8")
BUILD = re.search(r"^BUILD = (\d+)$", MAKE_DATA, re.M)[1]
STAYS = "The data folder is there and stays"
MAKES = "Installing Python"
VERSION = re.search(r"^DATA = (\d+)$", MAKE_DATA, re.M)[1]
OLD = "is from an older version and is made anew"


class Install(unittest.TestCase):
    def setUp(self):
        self.folder = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.folder)
        self.server = self.folder / "server"
        for name in ("python3", "apt-get"):
            self.write(self.folder / "bin" / name, "#!/bin/bash\nexit 1\n").chmod(0o755)
        for path, text in {"extract/make_data.py": MAKE_DATA, "extract/requirements.txt": "", "slrusted": "",
                           "extract/schema-extract": "", "package/runtime/host": "",
                           "package/slforge.toml": "dotnet_root\n", "package/slrusted.toml": "",
                           "lib.sh": (HERE / "lib.sh").read_text(encoding="utf-8")}.items():
            self.write(self.server / path, text)

    def write(self, path: Path, text: str) -> Path:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def data(self, **notes: str) -> None:
        names = re.findall(r'"(\w+)"', re.search(r"^WORLD = \((.*?)\)", MAKE_DATA, re.M | re.S)[1])
        self.assertIn("mapgen", names)
        self.write(self.server / "data/schema/schema.json", "{}")
        for name in names:
            self.write(self.server / f"data/world/{name}.json", "{}")
        for name, text in notes.items():
            self.write(self.server / "data/world" / {"note": "version.json", "old": ".made-from"}[name], text)

    def install(self) -> str:
        done = subprocess.run(["bash", str(HERE / "install.sh")], cwd=self.server, text=True, timeout=60,
                              env={"PATH": f"{self.folder / 'bin'}:/usr/bin:/bin"},
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.assertEqual(done.returncode == 0, (self.server / ".ready").exists(), done.stdout)
        return done.stdout

    def test_makes_data_when_there_is_none(self):
        self.assertIn(MAKES, self.install())

    def test_keeps_new_data(self):
        self.data(note=f'{{"build": {BUILD}, "data": {VERSION}}}\n')
        log = self.install()
        self.assertIn(STAYS, log)
        self.assertNotIn(MAKES, log)

    def test_makes_older_data_anew_and_keeps_it_when_that_fails(self):
        for notes in ({}, {"old": f"build {BUILD}\n0123abcd  -\n"}, {"note": f'{{"build": {BUILD}, "data": 1}}'}):
            with self.subTest(notes=notes):
                shutil.rmtree(self.server / "data", ignore_errors=True)
                self.data(**notes)
                log = self.install()
                self.assertIn(OLD, log)
                self.assertIn(MAKES, log)
                self.assertIn("the old data stays", log)
                self.assertTrue((self.server / ".ready").exists())
                self.assertTrue((self.server / "data/world/mapgen.json").exists())

    def test_an_update_does_not_make_data(self):
        self.data()
        self.write(self.server / ".update/trial", "")
        log = self.install()
        self.assertIn("press Reinstall", log)
        self.assertNotIn(MAKES, log)

    def test_makes_data_of_another_build_anew(self):
        for notes in ({"old": "build 1\n0123abcd  -\n"}, {"note": f'{{"build": 1, "data": {VERSION}}}'}):
            with self.subTest(notes=notes):
                shutil.rmtree(self.server / "data", ignore_errors=True)
                self.data(**notes)
                log = self.install()
                self.assertIn(MAKES, log)
                self.assertFalse((self.server / ".ready").exists())

    def test_makes_data_anew_when_a_file_is_missing(self):
        self.data(note=f'{{"build": {BUILD}, "data": {VERSION}}}')
        (self.server / "data/world/mapgen.json").unlink()
        log = self.install()
        self.assertIn("data/world/mapgen.json is missing", log)
        self.assertIn(MAKES, log)


if __name__ == "__main__":
    unittest.main()
