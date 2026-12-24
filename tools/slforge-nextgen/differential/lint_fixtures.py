#!/usr/bin/env python3
"""Static lint for the language-neutral differential fixtures.

This is a no-build, no-test check. It validates the fixture grammar that the
Rust and C# runners are expected to consume, the Stage 3 post-event anchor
rules, and that the on-disk inventory matches the Rust `EXPECTED_FIXTURES`
guard. It does not execute either pipeline.
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
FIXTURE_DIR = HERE / "fixtures"
RUNNER = HERE.parents[2] / "crates" / "slforge-nextgen-runtime" / "tests" / "differential.rs"


def fail(errors: list[str], message: str) -> None:
    errors.append(message)


def parse(path: Path, errors: list[str]) -> dict[str, dict[str, str]]:
    sections: dict[str, dict[str, str]] = {}
    current = ""
    for number, raw in enumerate(path.read_text(encoding="utf-8-sig").splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("[") and line.endswith("]"):
            current = line[1:-1].strip()
            sections.setdefault(current, {})
            continue
        if "=" not in line:
            fail(errors, f"{path.name}:{number}: not 'key = value' or a section header")
            continue
        key, value = (part.strip() for part in line.split("=", 1))
        if not current:
            fail(errors, f"{path.name}:{number}: entry before any section")
            continue
        if current == "handlers":
            if not key.isdigit() or int(key) < 1:
                fail(errors, f"{path.name}:{number}: handler key must be a positive index")
            sections.setdefault(current, {})[key] = value
        else:
            sections.setdefault(current, {})[key] = value
    return sections


SCALAR_KEYS = {
    "status", "errorCode", "isSuccess", "damageId", "damageType",
    "originalAmount", "appliedAmount", "killed", "committed", "wasCancelled",
    "cancelReason", "expectedRevision", "revision", "roundEpoch",
    "postDispatchTruncated",
}
POST_KEYS = {
    "post.count", "post.damageId", "post.victim", "post.attacker",
    "post.originalAmount", "post.appliedAmount", "post.damageType",
    "post.victimRevision", "post.killed",
}
HOOKS = {"none", "bumpRevision", "advanceRound", "advanceGeneration", "killVictim"}
BEFORE_ACTIONS = {
    "none", "setAmount", "setType", "cancel", "allow", "deny", "panic",
    "advanceRound", "bumpRevision", "advanceGeneration", "killVictim",
}
AFTER_ACTIONS = {"none", "capture", "panic"}


def action_name(token: str) -> str:
    return token.split(":", 1)[0].strip()


def lint_fixture(path: Path, errors: list[str]) -> None:
    sections = parse(path, errors)
    stem = path.stem
    scenario = sections.get("scenario", {})
    if scenario.get("id") != stem:
        fail(errors, f"{path.name}: [scenario] id must equal the file stem")
    if not scenario.get("description"):
        fail(errors, f"{path.name}: missing [scenario] description")

    hook = sections.get("hook", {}).get("beforeApply", "none")
    if hook not in HOOKS:
        fail(errors, f"{path.name}: unknown [hook] beforeApply {hook!r}")

    handlers = sections.get("handlers", {})
    capture_after_handlers = 0
    for index, spec in sorted(handlers.items(), key=lambda item: int(item[0])):
        parts = [part.strip() for part in spec.split("|")]
        if len(parts) != 6:
            fail(errors, f"{path.name}: handler {index} must have 6 '|'-separated fields")
            continue
        kind, _plugin, generation, priority, _name, actions = parts
        if kind not in {"before", "after"}:
            fail(errors, f"{path.name}: handler {index} has unknown kind {kind!r}")
            continue
        for numeric, label in ((generation, "generation"), (priority, "priority")):
            try:
                int(numeric)
            except ValueError:
                fail(errors, f"{path.name}: handler {index} has non-integer {label}")
        tokens = [token.strip() for token in actions.split(";") if token.strip()]
        if kind == "before":
            for token in tokens:
                if action_name(token) not in BEFORE_ACTIONS:
                    fail(errors, f"{path.name}: handler {index} before action {token!r} is not allowed")
        else:
            if actions.strip() in {"", "none"}:
                tokens = []
            for token in tokens:
                if action_name(token) not in AFTER_ACTIONS:
                    fail(errors, f"{path.name}: handler {index} after action {token!r} is not allowed")
                if action_name(token) == "capture":
                    capture_after_handlers += 1

    expected = sections.get("expected", {})
    if not expected:
        fail(errors, f"{path.name}: missing [expected] entries")
        return
    for key in expected:
        if key in SCALAR_KEYS or key in POST_KEYS:
            continue
        if key.startswith(("errorDetail.", "before.", "after.", "fault.", "world.")):
            continue
        fail(errors, f"{path.name}: unknown expected key {key!r}")

    post_fields = {key for key in expected if key.startswith("post.")}
    if post_fields and "post.count" not in post_fields:
        fail(errors, f"{path.name}: post.* fields require the post.count anchor")
    if "post.count" in post_fields:
        raw_count = expected["post.count"]
        try:
            count = int(raw_count)
        except ValueError:
            fail(errors, f"{path.name}: post.count must be an integer")
            count = -1
        if count < 0:
            fail(errors, f"{path.name}: post.count must not be negative")
        if count == 0:
            extra = post_fields - {"post.count"}
            if extra:
                fail(errors, f"{path.name}: post.count is 0 but also has {sorted(extra)}")
        elif count > 0:
            if capture_after_handlers == 0:
                fail(errors, f"{path.name}: post.count is {count} but no after handler has a capture action")
            # Every post field with a count > 0 is optional to assert; the
            # harness asserts only the keys present.

    # A trace observation for an after handler is only meaningful if an after
    # handler exists; this catches copy/paste mistakes in new fixtures.
    after_expected = [key for key in expected if key.startswith("after.")]
    after_subscriptions = [
        index for index, spec in handlers.items()
        if spec.split("|")[0].strip() == "after"
    ]
    if after_expected and not after_subscriptions:
        fail(errors, f"{path.name}: after.* trace expected but no after handler is subscribed")
    if after_subscriptions and not after_expected and int(expected.get("post.count", "0")) > 0:
        fail(errors, f"{path.name}: post.count > 0 but no after.* trace is expected")


def rust_expected_list(errors: list[str]) -> list[str]:
    text = RUNNER.read_text(encoding="utf-8")
    match = re.search(
        r"const EXPECTED_FIXTURES: \[&str; (\d+)\] = \[(.*?)\];",
        text,
        re.DOTALL,
    )
    if not match:
        fail(errors, "cannot locate EXPECTED_FIXTURES in the Rust runner")
        return []
    declared = int(match.group(1))
    names = re.findall(r'"([^"]+)"', match.group(2))
    if declared != len(names):
        fail(errors, f"EXPECTED_FIXTURES declares {declared} entries but lists {len(names)}")
    if len(set(names)) != len(names):
        fail(errors, "EXPECTED_FIXTURES contains duplicate names")
    return names


def main() -> int:
    errors: list[str] = []
    files = sorted(path.stem for path in FIXTURE_DIR.glob("*.fixture"))
    listed = rust_expected_list(errors)
    for name in sorted(set(listed) - set(files)):
        fail(errors, f"EXPECTED_FIXTURES lists missing fixture {name!r}")
    for name in sorted(set(files) - set(listed)):
        fail(errors, f"fixture {name!r} is not listed in EXPECTED_FIXTURES")
    for path in sorted(FIXTURE_DIR.glob("*.fixture")):
        lint_fixture(path, errors)

    if errors:
        print("differential fixture lint: FAIL")
        for error in errors:
            print(f"  - {error}")
        return 1
    print(f"differential fixture lint: PASS ({len(files)} fixtures, {len(listed)} expected entries)")
    print("static grammar/inventory check only; no Rust or C# build or test was run")
    return 0


if __name__ == "__main__":
    sys.exit(main())
