"""Exercise the standalone host with an independently built managed DLL."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
host = root / "SLForge.Host/bin/Debug/net8.0/SLForge.Host.dll"
fixture = root / "tests/FixturePlugin/bin/Debug/net8.0/FixturePlugin.dll"
with tempfile.TemporaryDirectory(prefix="slforge-host-test-") as temporary:
    directory = Path(temporary)
    log = directory / "lifecycle.log"
    shutil.copyfile(fixture, directory / fixture.name)
    (directory / "plugin.json").write_text(json.dumps({
        "id": "fixture", "entryAssembly": fixture.name, "entryType": "Fixture", "apiVersion": 1
    }), encoding="utf-8")
    def plugin_dir(name, entry, api=1, content=None):
        path = directory / name
        path.mkdir()
        if content is None:
            shutil.copyfile(fixture, path / fixture.name)
        else:
            (path / fixture.name).write_bytes(content)
        (path / "plugin.json").write_text(json.dumps({
            "id": name, "entryAssembly": fixture.name, "entryType": entry, "apiVersion": api
        }), encoding="utf-8")
        return str(path)

    incompatible = plugin_dir("incompatible", "Fixture", api=2)
    damaged = plugin_dir("damaged", "Fixture", content=b"not a DLL")
    failing = plugin_dir("failing", "FailingFixture")
    missing = plugin_dir("missing", "NoSuchType")
    commands = [
        {"command": "load", "directory": incompatible},
        {"command": "load", "directory": damaged},
        {"command": "load", "directory": failing},
        {"command": "load", "directory": missing},
        {"command": "load", "directory": str(directory)},
        {"command": "load", "directory": str(directory)},
        {"command": "list"},
        {"command": "unload", "id": "fixture"},
        {"command": "unload", "id": "fixture"},
        {"command": "load", "directory": str(directory)},
        {"command": "shutdown"},
    ]
    environment = dict(os.environ, SLFORGE_TEST_LOG=str(log))
    process = subprocess.run(["dotnet", str(host)], input="".join(json.dumps(c) + "\n" for c in commands),
                             text=True, capture_output=True, timeout=30, env=environment, check=True)
    responses = [json.loads(line) for line in process.stdout.splitlines()]
    assert [r["ok"] for r in responses] == [False, False, False, False, True, False, True, True, False, True, True], responses
    assert responses[6]["plugins"] == ["fixture"], responses
    assert log.read_text(encoding="utf-8").splitlines() == ["enabled", "disabled", "enabled", "disabled"]
    print("Host lifecycle smoke passed")
