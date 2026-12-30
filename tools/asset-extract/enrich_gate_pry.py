"""Add only authored gate pry animation to an existing private identities export.

Run after a fresh identities extraction from the same Dedicated assets. No
template or open/close state is replaced; keep this output local.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path


def animations(identities: dict) -> dict:
    result = {}
    for category in ("scene", "prefabs", "nested"):
        for identity in identities[category]:
            for behaviour in identity.get("behaviours", []):
                if behaviour["script"] not in (
                    "Interactables.Interobjects.PryableDoor",
                    "Interactables.Interobjects.Timed173PryableDoor",
                ):
                    continue
                door = behaviour.get("door") or {}
                animation = door.get("animation")
                if not animation or door.get("open_on_prying"):
                    continue
                key = (
                    category, identity.get("root"), identity.get("path"),
                    identity.get("asset_id"), identity.get("scene_id"),
                    identity["object"], behaviour["script"], behaviour["path"],
                )
                if key in result:
                    raise ValueError(f"ambiguous door identity: {key}")
                result[key] = animation
    return result


def enrich(base: dict, fresh: dict) -> int:
    donors = animations(fresh)
    edits = []
    for key, animation in animations(base).items():
        donor = donors.get(key) or {}
        pry = donor.get("pry")
        if pry is None:
            continue
        close = donor["compiled_curves"]["close"]
        if not all(b["attribute"] == 1 for c in (close, pry["clip"]) for b in c["bindings"]):
            # The live path is deliberately limited to translation-only gates.
            continue
        if ({k: v for k, v in animation.items() if k != "pry"}
                != {k: v for k, v in donor.items() if k != "pry"}):
            raise ValueError(f"open/close animation mismatch: {key}")
        if "pry" in animation and animation["pry"] != pry:
            raise ValueError(f"existing pry animation mismatch: {key}")
        edits.append((animation, pry))
    if not edits:
        raise ValueError("no authoritatively matched translation-only gates")
    for animation, pry in edits:
        animation["pry"] = pry
    return len(edits)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base", type=Path)
    parser.add_argument("fresh", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    base = json.loads(args.base.read_text(encoding="utf-8-sig"))
    fresh = json.loads(args.fresh.read_text(encoding="utf-8-sig"))
    count = enrich(base, fresh)
    with args.output.open("x", encoding="utf-8") as file:
        json.dump(base, file, indent=1, allow_nan=False)
    print(f"added or verified only {count} matched authored gate pry animations")


if __name__ == "__main__":
    main()
