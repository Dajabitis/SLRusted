"""Installs and updates made-up packages with the real scripts: python -I tools/egg/test_egg.py

Nothing is downloaded: a stand-in for curl gives the files of a local folder. SERVER_DIR takes the
place of /mnt/server in the script of the egg.
"""

import hashlib
import json
import os
import shutil
import subprocess
import tempfile
import unittest
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
SCRIPTS = ("install.sh", "start.sh", "update.sh", "lib.sh")
CURL = """#!/bin/bash
while [ $# -gt 0 ]; do case $1 in -o) out=$2; shift;; http*) url=$1;; esac; shift; done
echo "$url" >>"$GITHUB/requests"
file=$GITHUB/${url#https://github.com/Dajabitis/SLRusted/releases/}
file=${file/https:\\/\\//}
[ -f "$file" ] || exit 22
if [ -n "${out:-}" ]; then cp "$file" "$out"; else cat "$file"; fi
"""
# Writes the log of a real start, or ends before it. It stays until the log has been seen.
SERVER = """#!/bin/bash
echo "running {name}"
[ {starts} = 1 ] || exit 1
sleep 0.1
mkdir -p .config/ServerLogs/7777
echo "Server started in 0 s" >".config/ServerLogs/7777/Console {name}.txt"
for _ in $(/usr/bin/seq 100); do [ -f .update/trial ] || exit 0; /usr/bin/sleep 0.05; done
"""


# What the scripts read of the real one. `note` only makes it another file.
MAKE_DATA = """BUILD = {build}
DATA = {needs}
WORLD = (
    {world}
)
"""


class Egg(unittest.TestCase):
    def setUp(self):
        self.folder = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.folder)
        self.server = self.folder / "server"
        self.github = self.folder / "github"
        programs = self.folder / "bin"
        for folder in (self.server, self.github, programs):
            folder.mkdir()
        for name, text in (("curl", CURL), ("sleep", "#!/bin/bash\nexec /usr/bin/sleep 0.05\n")):
            (programs / name).write_text(text)
            (programs / name).chmod(0o755)
        egg = json.loads((HERE / "egg-slrusted.json").read_text(encoding="utf-8"))
        script = egg["scripts"]["installation"]["script"]
        self.assertEqual(script.count("cd /mnt/server"), 1)
        self.install_script = script.replace("cd /mnt/server", 'cd "$SERVER_DIR"')
        self.startup = egg["startup"]
        self.env = {"PATH": f"{programs}:/usr/bin:/bin", "HOME": str(self.folder), "GITHUB": str(self.github),
                    "SERVER_DIR": str(self.server), "SERVER_PORT": "7777"}
        self.env |= {variable["env_variable"]: variable["default_value"] for variable in egg["variables"]}

    def package(self, name: str, to: Path, build: int = 27538155, world: tuple[str, ...] = ("items",), needs: int = 2,
                starts: bool = True, installer: str | None = None):
        data = MAKE_DATA.format(build=build, world="".join(f'"{file}", ' for file in world), needs=needs)
        files = {script: (HERE / script).read_text(encoding="utf-8") for script in SCRIPTS}
        files |= {"slrusted": SERVER.format(name=name, starts=int(starts)), "extract/make_data.py": data,
                  "extract/requirements.txt": "", "extract/schema-extract": "", "package/name": name,
                  "package/runtime/name": name, "package/LabApi/name": name,
                  "package/slforge.toml": "dotnet_root\n", "package/slrusted.toml": "from the package\n"}
        if installer:
            files["install.sh"] = installer
        to.parent.mkdir(parents=True, exist_ok=True)
        with zipfile.ZipFile(to, "w") as archive:
            for path, text in files.items():
                archive.writestr(path, text)
        # The real installer makes `data` from the game; here it is there already.
        folder = self.server / "data/world"
        if not folder.exists():
            folder.mkdir(parents=True)
            (folder / "items.json").write_text("{}")
            (self.server / "data/schema").mkdir()
            (self.server / "data/schema/schema.json").write_text("{}")
            (folder / "version.json").write_text(json.dumps({"build": build, "data": 2}))

    def publish(self, name: str, channel: str = "latest/download", **options):
        archive = self.github / channel / "slrusted.zip"
        self.package(name, archive, **options)
        digest = hashlib.sha256(archive.read_bytes()).hexdigest()
        archive.with_name("slrusted.zip.sha256").write_text(f"{digest}  slrusted.zip\n")

    def bash(self, script: str, **variables: str) -> str:
        done = subprocess.run(["bash", "-c", script], cwd=self.server, env=self.env | variables, text=True,
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60)
        return done.stdout

    def install(self, **variables: str) -> str:
        return self.bash(self.install_script, **variables)

    def start(self, **variables: str) -> str:
        return self.bash(self.startup, **variables)

    def requests(self) -> list[str]:
        log = self.github / "requests"
        return log.read_text().splitlines() if log.exists() else []

    def assertVersion(self, name: str):
        for file in ("package/name", ".config/SLForge/runtime/name"):
            self.assertEqual((self.server / file).read_text(), name)

    def test_installs_the_channel(self):
        self.publish("numbered")
        self.publish("commit", "download/nightly")
        self.assertIn("press Start", self.install())
        self.assertVersion("numbered")
        self.assertIn("running numbered", self.start())
        self.install(CHANNEL="nightly")
        self.assertVersion("commit")

    def test_says_what_to_do_without_a_release(self):
        self.assertIn("choose the channel nightly", self.install())
        self.assertIn("choose the channel nightly", self.start())

    def test_keeps_the_installed_version_without_github(self):
        self.publish("one")
        self.install()
        shutil.rmtree(self.github / "latest")
        self.assertIn("already here", self.install())
        self.assertIn("running one", self.start())
        self.assertIn("running one", self.start(AUTO_UPDATE="1"))

    def test_refuses_a_package_with_another_checksum(self):
        self.publish("one")
        self.install()
        self.publish("two")
        (self.github / "latest/download/slrusted.zip.sha256").write_text("0" * 64 + "  slrusted.zip\n")
        self.install()
        self.assertVersion("one")
        self.assertIn("The download failed", self.start(AUTO_UPDATE="1"))
        self.assertVersion("one")

    def test_user_upload_asks_github_nothing(self):
        self.publish("one")
        self.assertIn("Upload slrusted.zip", self.install(USER_UPLOAD="1"))
        self.package("mine", self.server / "slrusted.zip")
        self.install(USER_UPLOAD="1")
        self.assertVersion("mine")
        self.assertIn("running mine", self.start(USER_UPLOAD="1", AUTO_UPDATE="1"))
        self.assertEqual(self.requests(), [])
        (self.server / "slrusted.zip").write_text("half a file")
        self.assertIn("damaged", self.install(USER_UPLOAD="1"))
        self.assertIn("running mine", self.start(USER_UPLOAD="1"))

    def test_an_upload_stays_when_it_is_off(self):
        self.publish("one")
        self.package("mine", self.server / "slrusted.zip")
        self.assertIn("not used", self.install())
        self.assertVersion("one")
        self.assertTrue((self.server / "slrusted.zip").exists())

    def test_updates_only_when_told_to(self):
        self.publish("one")
        self.install()
        (self.server / "slrusted.toml").write_text("mine\n")
        self.publish("two")
        self.assertIn("running one", self.start())
        self.assertIn("running two", self.start(AUTO_UPDATE="1"))
        self.assertVersion("two")
        self.assertEqual((self.server / "slrusted.toml").read_text(), "mine\n")
        self.assertFalse((self.server / ".update/previous").exists())
        before = len(self.requests())
        self.assertIn("This is the newest", self.start(AUTO_UPDATE="1"))
        self.assertEqual(len(self.requests()), before + 1)

    def test_goes_back_when_the_new_version_does_not_start(self):
        self.publish("one")
        self.install()
        self.publish("broken", starts=False)
        self.assertIn("running broken", self.start(AUTO_UPDATE="1"))
        text = self.start(AUTO_UPDATE="1")
        self.assertIn("going back", text)
        self.assertIn("waiting for the next one", text)
        self.assertIn("running one", text)
        self.assertVersion("one")
        self.assertIn("running one", self.start(AUTO_UPDATE="1"))
        self.publish("three")
        self.assertIn("running three", self.start(AUTO_UPDATE="1"))

    def test_goes_back_when_the_installer_of_the_new_version_fails(self):
        self.publish("one")
        self.install()
        self.publish("broken", installer="rm -f .ready; exit 1\n")
        text = self.start(AUTO_UPDATE="1")
        self.assertIn("The update failed", text)
        self.assertIn("running one", text)
        self.assertVersion("one")

    def test_new_data_waits_for_a_reinstall(self):
        self.publish("one")
        self.install()
        for needs in ({"build": 99999999}, {"world": ("items", "more")}):
            self.publish("two", **needs)
            self.assertIn("press Reinstall", self.start(AUTO_UPDATE="1"))
            before = len(self.requests())
            text = self.start(AUTO_UPDATE="1")
            self.assertIn("press Reinstall", text)
            self.assertIn("running one", text)
            self.assertEqual(len(self.requests()), before + 1, "the package is not downloaded again")

    def test_data_of_the_same_build_stays(self):
        self.publish("one")
        self.assertNotIn("older version", self.install())
        # The container of a running server cannot make data, so the update goes on without.
        self.publish("two", needs=3)
        text = self.start(AUTO_UPDATE="1")
        self.assertIn("The data folder is from an older version, press Reinstall", text)
        self.assertIn("running two", text)
        # Data from before it had a number.
        (self.server / "data/world/version.json").unlink()
        self.publish("three")
        self.assertIn("running three", self.start(AUTO_UPDATE="1"))

    def test_another_channel_can_be_older(self):
        self.publish("commit", "download/nightly")
        self.install(CHANNEL="nightly")
        self.publish("numbered")
        text = self.start(AUTO_UPDATE="1")
        self.assertIn("can be an older version", text)
        self.assertIn("running numbered", text)

    def test_another_repository(self):
        self.publish("ours")
        places = {
            "https://github.com/Some-One/My.Server_2": "releases/latest/download",
            "https://gitea.example:3000/someone/server": "releases/download/latest",
            "https://gitlab.example/group/sub/server": "-/releases/permalink/latest/downloads",
        }
        for repo, place in places.items():
            with self.subTest(repo):
                name = repo.split("/")[2].split(":")[0]
                self.publish(name, f"{repo.removeprefix('https://')}/{place}")
                self.install(REPO_URL=repo)
                self.assertVersion(name)
                text = self.start(AUTO_UPDATE="1")
                self.assertIn("from https://github.com/Dajabitis/SLRusted", text)
                self.assertVersion("ours")
                self.assertIn(f"running {name}", self.start(AUTO_UPDATE="1", REPO_URL=f"{repo}.git"))
                self.assertIn("This is the newest", self.start(AUTO_UPDATE="1", REPO_URL=f"{repo}/"))
        # A server from before the variable existed does not have it.
        self.assertIn("running ours", self.start(AUTO_UPDATE="1", REPO_URL=""))

    def test_nightly_of_another_repository(self):
        places = {"gitea.example": "releases/download/nightly", "gitlab.example": "-/releases/nightly/downloads"}
        for host, place in places.items():
            with self.subTest(host):
                self.publish(host, f"{host}/a/b/{place}")
                self.install(REPO_URL=f"https://{host}/a/b", CHANNEL="nightly")
                self.assertVersion(host)

    def test_a_page_is_no_checksum(self):
        self.publish("one")
        self.install()
        page = self.github / "gitlab.example/a/b/-/releases/permalink/latest/downloads/slrusted.zip.sha256"
        page.parent.mkdir(parents=True)
        page.write_text("<html>Sign in</html>")
        text = self.start(AUTO_UPDATE="1", REPO_URL="https://gitlab.example/a/b")
        self.assertIn("cannot be reached or has no release", text)
        self.assertIn("running one", text)

    def test_refuses_what_is_no_link(self):
        wrong = ("SLRusted", "Dajabitis/SLRusted", "http://github.com/a/b", "https://github.com/a", "file:///etc/passwd",
                 "https://me:secret@github.com/a/b", "https://github.com/a/b?x=/", "https://github.com/a/b c",
                 "https://$(id)/a/b", "git@github.com:a/b.git")
        for repo in wrong:
            with self.subTest(repo):
                self.assertIn("REPO_URL has to be", self.install(REPO_URL=repo))
        self.assertEqual(self.requests(), [])
        self.assertIn("REPO_URL has to be", self.start(), "the console says why nothing starts")
        self.publish("one")
        self.install()
        text = self.start(AUTO_UPDATE="1", REPO_URL="SLRusted")
        self.assertIn("REPO_URL has to be", text)
        self.assertIn("running one", text)


if __name__ == "__main__":
    unittest.main()
