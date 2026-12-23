"""Read selected resource fields with exact Wave 9 metadata."""
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import scene_values

WAVE9 = "22c2ca83020ab0995ffbd8ce7a230628b343e8588bb5df33178edd74ee3f61e6"


if __name__ == "__main__":
    ref, prior, scripts, contracts, output = map(Path, sys.argv[1:])
    report = scene_values.export(ref, prior, scripts, contracts, wave=WAVE9, asset="resources.assets")
    report["resources"] = report.pop("scene")
    raw = json.dumps(report, indent=2, allow_nan=False)
    with output.open("x", encoding="utf8") as file:
        file.write(raw)
    print(sum(bool(row["known_slots"]) for row in report["resources"]))
