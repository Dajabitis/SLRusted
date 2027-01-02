"""Writes the texts of the releases on GitHub from CHANGELOG.md and the commits.

python -I tools/egg/release_notes.py nightly
python -I tools/egg/release_notes.py release <version> [note]
python -I tools/egg/release_notes.py mark <version> <commit>
"""

import re
import subprocess
import sys
from pathlib import Path

CHANGELOG = Path("CHANGELOG.md")
VERSION = re.compile(r"\d+\.\d+\.\d+(-[0-9A-Za-z]+(\.[0-9A-Za-z]+)*)?")
UNPUBLISHED = "· unpublished,"
MOST_COMMITS = 30
REPOSITORY = "https://github.com/Dajabitis/SLRusted"
INSTALL = f"""## Install

Import `egg-slrusted.json` in your game panel, or put `slrusted.zip` on your server and press Reinstall.
See [the guide]({REPOSITORY}/blob/dev/docs/EGG.md).

`slrusted-windows.zip` is only the server program for Windows, without plugins; its README says what it needs.

No files of the game are included."""


def git(*args: str) -> str:
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True, encoding="utf-8").stdout.strip()


def last_release(commit: str) -> str | None:
    """The newest release that `commit` comes after."""
    tags = git("tag", "--list", "[0-9]*", "--merged", commit, "--sort=-creatordate").splitlines()
    return tags[0] if tags else None


def sections(changelog: str) -> list[tuple[str, str]]:
    """The heading and the text of every section, the newest first."""
    parts = re.split(r"^## (.*)\n", changelog, flags=re.MULTILINE)
    return [(heading.strip(), text.strip()) for heading, text in zip(parts[1::2], parts[2::2])]


def new_sections(changelog: str, before: str) -> list[tuple[str, str]]:
    """Those that `before` has not. The end of a heading does not count: a release changes it."""
    def key(section: tuple[str, str]) -> tuple[str, str]:
        return section[0].split(" · ")[0], section[1]

    known = {key(section) for section in sections(before)}
    return [section for section in sections(changelog) if key(section) not in known]


def link(commit: str) -> str:
    return f"[{commit[:8]}]({REPOSITORY}/commit/{commit})"


def nightly() -> str:
    since = last_release("HEAD")
    commits = git("log", "--no-merges", "--format=%H %s", f"{since}..HEAD" if since else "HEAD").splitlines()
    head = git("rev-parse", "HEAD")
    lines = ["The newest build of `dev`, made by GitHub after every commit. It can have bugs.", "",
             f"Commit {link(head)}", "",
             f"## Changes since {since}" if since else "## Newest changes", ""]
    for line in commits[:MOST_COMMITS]:
        commit, _, subject = line.partition(" ")
        lines.append(f"- {subject} \\[{link(commit)}\\]")
    if since and len(commits) > MOST_COMMITS:
        lines.append(f"- [and {len(commits) - MOST_COMMITS} more]({REPOSITORY}/compare/{since}...{head})")
    return "\n".join([*lines, "", INSTALL])


def release(version: str, note: str) -> str:
    if not VERSION.fullmatch(version):
        sys.exit(f"{version!r} is not a version such as 2027.1.1-1")
    if git("tag", "--list", version):
        sys.exit(f"{version} has been released already")
    before = last_release("HEAD")
    parts = [note.strip()] if note.strip() else []
    if before is None:
        # The changelog goes back to the beginning of the project.
        if not parts:
            sys.exit("The first release needs a text of its own")
    else:
        changes = new_sections(CHANGELOG.read_text(encoding="utf-8"), git("show", f"{before}:{CHANGELOG}"))
        if not changes and not parts:
            sys.exit(f"CHANGELOG.md has nothing new since {before}")
        parts += [f"## {heading.split(' · ')[0]}\n\n{text}" for heading, text in changes]
    return "\n\n".join([*parts, INSTALL])


def mark(version: str, commit: str) -> None:
    """Names the version in the headings that `commit` had and that were not released yet."""
    released = {heading for heading, _ in sections(git("show", f"{commit}:{CHANGELOG}")) if UNPUBLISHED in heading}
    lines = CHANGELOG.read_text(encoding="utf-8").split("\n")
    for index, line in enumerate(lines):
        if line.startswith("## ") and line[3:].strip() in released:
            lines[index] = line.replace(UNPUBLISHED, f"· {version},")
    CHANGELOG.write_text("\n".join(lines), encoding="utf-8", newline="\n")


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["nightly"]:
            print(nightly())
        case ["release", version]:
            print(release(version, ""))
        case ["release", version, note]:
            print(release(version, note))
        case ["mark", version, commit]:
            mark(version, commit)
        case _:
            sys.exit(__doc__)
