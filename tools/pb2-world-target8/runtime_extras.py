"""Add optional PB2 assets used by the local server, excluding audio and live account data."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import runtime_export as runtime
from cassie import extract_cassie
from disguises import extract_disguises
from server_roles import extract_server_roles


def export(ref, derived, world):
    for name, folder, digest in (
        ("chopper", "geometry-only-retry1", "3c45ac1a9fb80cf073d20097b765bc9c121d56451e5f1169f81cb17febb3d987"),
        ("locker_anim", "locker-owner-override-verified", "41ca8dc2af7a1c412e0ceedf61222b4f99052d9ed1628d0a9ecd9e32fb4ddf67"),
    ):
        path = world / (name + ".json")
        content = runtime.e.pinned(derived / folder / "world" / path.name, digest)
        if path.exists():
            runtime.e.pinned(path, digest)
        else:
            with path.open("xb") as file:
                file.write(content)
    ex = runtime.Dedicated(ref, None)
    for name, fn in (
        ("disguises", lambda: extract_disguises(ex)),
        ("server_roles", lambda: extract_server_roles(ex, runtime.PREFAB_FILES)),
        ("cassie", lambda: extract_cassie(ex, "level2")),
    ):
        path = world / (name + ".json")
        if path.exists():
            continue
        data = fn()
        if name == "server_roles":
            data.pop("fields")
        runtime.dump(path, data)
        print(name, len(data.get({"server_roles": "named_colors", "cassie": "lines"}.get(name, name), [])))


if __name__ == "__main__":
    export(*map(Path, sys.argv[1:]))
