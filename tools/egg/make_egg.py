"""Writes the egg for Pterodactyl, Pelican and Calagopus: python -I tools/egg/make_egg.py"""

import json
from pathlib import Path

HERE = Path(__file__).resolve().parent


def variable(name: str, env: str, default: str, description: str, rules: str) -> dict:
    return {"name": name, "description": description, "env_variable": env, "default_value": default,
            "user_viewable": True, "user_editable": True, "rules": rules, "field_type": "text"}


egg = {
    "_comment": "Written by tools/egg/make_egg.py",
    "meta": {"version": "PTDL_v2", "update_url": None},
    "exported_at": "2026-12-25T00:00:00+00:00",
    "name": "SLRusted",
    "author": "slrusted@example.com",
    "description": "SCP: Secret Laboratory server written in Rust. Upload slrusted.zip, then press Reinstall.",
    "features": [],
    "docker_images": {".NET 10": "ghcr.io/parkervcp/yolks:dotnet_10"},
    "file_denylist": [],
    "startup": "if [ -f .ready ]; then bash start.sh; else cat install.log; fi",
    "config": {
        "files": "{}",
        "startup": json.dumps({"done": "Server started in"}),
        "logs": "{}",
        "stop": "quit",
    },
    "scripts": {"installation": {
        "script": (HERE / "egg-install.sh").read_text(encoding="utf-8"),
        "container": "ghcr.io/parkervcp/installers:debian",
        "entrypoint": "bash",
    }},
    "variables": [
        variable("Slots", "MAX_PLAYERS", "20", "How many players can join.", "required|integer|between:1,100"),
        variable("Tickrate", "TICKRATE", "60", "Server updates per second.", "required|integer|between:10,120"),
        variable("Steam branch", "STEAM_BRANCH", "public-beta",
                 "Branch of the SCP:SL dedicated server the game data comes from.", "required|string|max:40"),
    ],
}
(HERE / "egg-slrusted.json").write_text(json.dumps(egg, indent=4) + "\n", encoding="utf-8")
