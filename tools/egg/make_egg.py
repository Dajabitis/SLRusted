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
    "description": "SCP: Secret Laboratory server written in Rust. Reinstall gets the newest version.",
    "features": [],
    "docker_images": {".NET 10": "ghcr.io/parkervcp/yolks:dotnet_10"},
    "file_denylist": [],
    "startup": "if [ -f .ready ] || [ -f .update/trial ]; then bash start.sh; else cat install.log; fi",
    "config": {
        "files": "{}",
        "startup": json.dumps({"done": "Server started in"}),
        "logs": "{}",
        "stop": "quit",
    },
    "scripts": {"installation": {
        "script": "#!/bin/bash\n" + "".join(
            (HERE / name).read_text(encoding="utf-8") for name in ("lib.sh", "egg-install.sh")),
        "container": "ghcr.io/parkervcp/installers:debian",
        "entrypoint": "bash",
    }},
    "variables": [
        variable("Repository", "REPO_URL", "https://github.com/Dajabitis/SLRusted",
                 "Link of the repository SLRusted comes from: GitHub, GitLab, Gitea or Forgejo, with releases. The "
                 "server runs what it downloads, so only use one you trust. Press Reinstall after a change.",
                 "required|url|starts_with:https://|max:200"),
        variable("Channel", "CHANNEL", "release",
                 "release: the newest version with a number. nightly: the newest build of every commit, which can "
                 "have bugs. Press Reinstall after a change.", "required|string|in:release,nightly"),
        variable("Auto update", "AUTO_UPDATE", "0",
                 "On: gets the newest version of the channel at every start and restart.", "required|boolean"),
        variable("User upload", "USER_UPLOAD", "0",
                 "On: nothing comes from the repository. Upload your own slrusted.zip to the main folder and press "
                 "Reinstall.",
                 "required|boolean"),
        variable("Steam branch", "STEAM_BRANCH", "public-beta",
                 "Branch of the SCP:SL dedicated server the game data comes from.", "required|string|max:40"),
    ],
}
(HERE / "egg-slrusted.json").write_text(json.dumps(egg, indent=4) + "\n", encoding="utf-8")
