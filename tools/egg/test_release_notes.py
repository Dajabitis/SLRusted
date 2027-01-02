"""python -I tools/egg/test_release_notes.py"""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().with_name("release_notes.py")
OLD = "## Old · unpublished, 2026-12-01\n\n- Old change.\n"


class ReleaseNotes(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.git("init", "-q")
        self.commit("Start", OLD)

    def git(self, *args: str) -> str:
        env = {"PATH": os.environ["PATH"], "HOME": str(self.root), "GIT_CONFIG_NOSYSTEM": "1"}
        for who in ("AUTHOR", "COMMITTER"):
            env |= {f"GIT_{who}_NAME": "Test", f"GIT_{who}_EMAIL": "test@example.com"}
        return subprocess.run(["git", *args], cwd=self.root, env=env, check=True, capture_output=True,
                              text=True).stdout.strip()

    def commit(self, subject: str, changelog: str):
        (self.root / "CHANGELOG.md").write_text("# Changelog\n\n" + changelog, encoding="utf-8")
        self.git("add", ".")
        self.git("commit", "-q", "--allow-empty", "-m", subject)

    def notes(self, *args: str) -> str:
        done = subprocess.run([sys.executable, "-I", SCRIPT, *args], cwd=self.root, capture_output=True, text=True)
        return done.stdout + done.stderr

    def test_a_release_lists_what_is_new_in_the_changelog(self):
        self.assertIn("needs a text", self.notes("release", "0.1.0"))
        self.assertTrue(self.notes("release", "0.1.0", "Hello").startswith("Hello\n"))
        self.git("tag", "0.1.0")
        self.assertIn("nothing new", self.notes("release", "0.2.0"))
        self.assertIn("already", self.notes("release", "0.1.0", "Again"))
        self.assertIn("not a version", self.notes("release", "v0.2"))
        # The heading of the first got its version after the tag, which makes it no new change.
        self.notes("mark", "0.1.0", "0.1.0")
        old = (self.root / "CHANGELOG.md").read_text(encoding="utf-8").removeprefix("# Changelog\n\n")
        self.assertIn("## Old · 0.1.0, 2026-12-01", old)
        self.commit("Add new", "## New · unpublished, 2026-12-02\n\n- New change.\n\n" + old)
        text = self.notes("release", "0.2.0", "Make a backup first.")
        self.assertTrue(text.startswith("Make a backup first.\n\n## New\n\n- New change.\n"))
        self.assertNotIn("Old", text)

    def test_marks_only_what_was_released(self):
        released = self.git("rev-parse", "HEAD")
        self.commit("Later", "## Later · unpublished, 2026-12-02\n\n- Later.\n\n" + OLD)
        self.notes("mark", "0.1.0", released)
        text = (self.root / "CHANGELOG.md").read_text(encoding="utf-8")
        self.assertIn("## Later · unpublished, 2026-12-02", text)
        self.assertIn("## Old · 0.1.0, 2026-12-01", text)

    def test_nightly_lists_the_commits_since_the_release(self):
        self.git("tag", "nightly")
        self.assertIn("- Start", self.notes("nightly"))
        self.git("tag", "0.1.0")
        self.commit("Fix doors", OLD)
        text = self.notes("nightly")
        head = self.git("rev-parse", "HEAD")
        link = f"[{head[:8]}](https://github.com/Dajabitis/SLRusted/commit/{head})"
        self.assertIn(f"## Changes since 0.1.0\n\n- Fix doors \\[{link}\\]\n", text)
        self.assertNotIn("- Start", text)
        self.assertIn(self.git("rev-parse", "HEAD"), text)

    def test_nightly_links_to_the_commits_it_leaves_out(self):
        self.git("tag", "0.1.0")
        for number in range(32):
            self.commit(f"Change {number}", OLD)
        text = self.notes("nightly")
        head = self.git("rev-parse", "HEAD")
        self.assertIn(f"- [and 2 more](https://github.com/Dajabitis/SLRusted/compare/0.1.0...{head})\n", text)
        self.assertNotIn("- Change 1 ", text)


if __name__ == "__main__":
    unittest.main()
