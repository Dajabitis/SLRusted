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
MORE = "may read more from the game"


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

    def data(self, stamp: str | None) -> None:
        names = re.findall(r'"(\w+)"', re.search(r"^WORLD = \((.*?)\)", MAKE_DATA, re.M | re.S)[1])
        self.assertIn("mapgen", names)
        self.write(self.server / "data/schema/schema.json", "{}")
        for name in names:
            self.write(self.server / f"data/world/{name}.json", "{}")
        if stamp is not None:
            self.write(self.server / "data/world/.made-from", stamp)

    def install(self) -> str:
        done = subprocess.run(["bash", str(HERE / "install.sh")], cwd=self.server, text=True, timeout=60,
                              env={"PATH": f"{self.folder / 'bin'}:/usr/bin:/bin"},
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.assertEqual(done.returncode == 0, (self.server / ".ready").exists(), done.stdout)
        return done.stdout

    def test_makes_data_when_there_is_none(self):
        self.assertIn(MAKES, self.install())

    def test_keeps_data_of_the_same_build(self):
        for stamp in (None, "0123abcd  -\n", f"build {BUILD}\n0123abcd  -\n"):
            with self.subTest(stamp=stamp):
                self.data(stamp)
                log = self.install()
                self.assertIn(STAYS, log)
                self.assertIn(MORE, log)
                self.assertNotIn(MAKES, log)

    def test_says_nothing_more_when_the_extractors_are_the_same(self):
        own = subprocess.run("cat extract/*.py extract/requirements.txt extract/schema-extract | sha256sum",
                             shell=True, cwd=self.server, capture_output=True, text=True, check=True).stdout
        self.data(f"build {BUILD}\n{own}")
        log = self.install()
        self.assertIn(STAYS, log)
        self.assertNotIn(MORE, log)

    def test_makes_data_of_another_build_anew(self):
        self.data("build 1\n0123abcd  -\n")
        self.assertIn(MAKES, self.install())

    def test_makes_data_anew_when_a_file_is_missing(self):
        self.data(f"build {BUILD}\n")
        (self.server / "data/world/mapgen.json").unlink()
        log = self.install()
        self.assertIn("data/world/mapgen.json is missing", log)
        self.assertIn(MAKES, log)


if __name__ == "__main__":
    unittest.main()
