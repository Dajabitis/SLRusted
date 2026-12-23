"""Read selected resource fields with exact Wave 10 metadata."""
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import scene_values

WAVE10 = "7970c7783c59b5c9016424b6e1979d26844ba758c84a28682445ee1e942224f7"


if __name__ == "__main__":
    ref, prior, scripts, contracts, output = map(Path, sys.argv[1:])
    report = scene_values.export(ref, prior, scripts, contracts, wave=WAVE10, asset="resources.assets")
    report["resources"] = report.pop("scene")
    raw = json.dumps(report, indent=2, allow_nan=False)
    with output.open("x", encoding="utf8") as file:
        file.write(raw)
    print(sum(bool(row["known_slots"]) for row in report["resources"]))
